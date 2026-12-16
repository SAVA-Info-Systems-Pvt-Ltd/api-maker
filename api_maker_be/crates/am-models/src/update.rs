//! The update of a document : what `Model.findOneAndUpdate(filter, { $set: given })` of mongoose sends.
//!
//! The given values are cast where they are (their order stays), what the schema does not know is left out, a
//! list of sub documents is built like new documents, and the times are kept : `updatedAt` becomes now, the
//! time of creation can not be changed.

use bson::{Bson, Document};

use crate::cast::{self, is_nullish};
use crate::document::{Context, build, to_object};
use crate::error::{CastError, Error};
use crate::schema::{CREATED_AT, Kind, Model, Path, PathType, Schema, UPDATED_AT};

/// What a key of an update is, in a schema.
enum Found<'a> {
    /// A path.
    Path(&'a Path),
    /// One sub document of a list.
    Item(&'a Path, &'a Schema),
}

/// The schema type of a key, also of one inside the sub documents of a list (`hooks.0.name`, `hooks.$.name`).
fn find<'a>(schema: &'a Schema, key: &str) -> Option<Found<'a>> {
    if let Some(path) = schema.path(key) {
        return Some(Found::Path(path));
    }
    let parts: Vec<&str> = key.split('.').collect();
    for length in (1..parts.len()).rev() {
        let Some(path) = schema.path(&parts[..length].join(".")) else { continue };
        let mut rest = &parts[length..];
        let positional = |part: &str| part.starts_with('$') || part.bytes().all(|byte| byte.is_ascii_digit());
        return match &path.kind {
            Kind::Mixed => Some(Found::Path(path)),
            Kind::Documents(sub) => {
                let had_position = rest.first().is_some_and(|part| positional(part));
                if had_position {
                    rest = &rest[1..];
                }
                if rest.is_empty() {
                    return had_position.then_some(Found::Item(path, sub));
                }
                find(sub, &rest.join("."))
            }
            Kind::Array(of) if rest.len() == 1 && positional(rest[0]) => Some(Found::Path(of)),
            _ => None,
        };
    }
    None
}

/// A value of `$set`, cast for its schema type.
fn cast_value(found: &Found<'_>, value: &Bson, context: &mut Context<'_>) -> Result<Bson, CastError> {
    let (path, sub_schema, single) = match found {
        Found::Path(path) => match &path.kind {
            Kind::Documents(sub) => (*path, sub.as_ref(), false),
            _ => return cast::scalar(path, value, &path.name),
        },
        Found::Item(path, sub) => (*path, *sub, true),
    };
    if is_nullish(value) {
        return Ok(value.clone());
    }
    let wrapped;
    let items = match value {
        Bson::Array(items) if !single => items,
        other => {
            wrapped = vec![other.clone()];
            &wrapped
        }
    };
    let mut documents = Vec::with_capacity(items.len());
    for item in items {
        // What is falsy is left alone.
        if !am_value::js::value::is_truthy(item) {
            documents.push(item.clone());
            continue;
        }
        match build(sub_schema, item, context, false, true) {
            Ok(built) => documents.push(Bson::Document(to_object(sub_schema, &built))),
            Err(thrown) => {
                return Err(CastError::new("embedded", item.clone(), &path.name).because_of(thrown.into_reason(item)));
            }
        }
    }
    if single { Ok(documents.into_iter().next().unwrap_or(Bson::Null)) } else { Ok(Bson::Array(documents)) }
}

/// `walkUpdatePath` : the keys from the last to the first, as mongoose goes through them. The first value which
/// can not be cast ends it.
fn walk(schema: &Schema, object: &mut Document, prefix: &str, context: &mut Context<'_>) -> Result<(), CastError> {
    let keys: Vec<String> = object.keys().cloned().collect();
    for key in keys.iter().rev() {
        let Some(value) = object.get(key).cloned() else { continue };
        let full = format!("{prefix}{key}");
        let found = find(schema, &full);
        let immutable = match &found {
            Some(Found::Path(path)) => path.immutable,
            _ => false,
        };
        if immutable {
            object.remove(key);
            continue;
        }
        match (&found, &value) {
            (None, Bson::Document(_)) => match schema.path_type(&full) {
                PathType::Nested => {
                    if let Some(Bson::Document(inner)) = object.get_mut(key) {
                        walk(schema, inner, &format!("{full}."), context)?;
                    }
                }
                _ => {
                    object.remove(key);
                }
            },
            // A nested path which gets something that is no object holds it as it is.
            (None, _) => {
                if schema.path_type(&full) != PathType::Nested {
                    object.remove(key);
                }
            }
            (Some(found), _) => {
                // A schema type reached through a position or a sub document names the whole key in its errors
                // (`castForQuery` sets `err.path = this.$fullPath`), its message the path of the type.
                let cast = cast_value(found, &value, context).map_err(|mut error| {
                    let name = match found {
                        Found::Path(path) | Found::Item(path, _) => &path.name,
                    };
                    if schema.path(&full).is_none() && error.path == *name {
                        error.full_path = Some(full.as_str().into());
                    }
                    error
                })?;
                if matches!(cast, Bson::Undefined) {
                    object.remove(key);
                } else {
                    object.insert(key.clone(), cast);
                }
            }
        }
    }
    Ok(())
}

/// The update mongoose sends for `findOneAndUpdate(filter, { $set: given })`. Empty when there is nothing to
/// set (mongoose then only reads the document).
///
/// # Errors
///
/// The first value which does not fit its path, the last key first.
pub fn update(model: &Model, given: &Document, context: &mut Context<'_>) -> Result<Document, Error> {
    let schema = model.schema.as_ref();
    let mut set = given.clone();
    let mut update = Document::new();
    if schema.timestamps {
        set.insert(UPDATED_AT, Bson::DateTime(context.now));
        let mut on_insert = Document::new();
        on_insert.insert(CREATED_AT, Bson::DateTime(context.now));
        update.insert("$setOnInsert", on_insert);
    }
    walk(schema, &mut set, "", context).map_err(Error::Cast)?;
    if !set.is_empty() {
        update.insert("$set", set);
    }
    Ok(update)
}
