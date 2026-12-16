//! The filter of a query, cast for a schema the way `Query.prototype.cast` of mongoose does it.
//!
//! The values of the paths the schema knows are cast (an id written as text becomes an id, `trim` is applied),
//! also inside `$in`, `$ne`, `$or` and the like; what the schema does not know stays as it is. A filter with
//! something this module does not model is [`Refused::NotModelled`] : the caller has to find another way
//! instead of sending a filter which may differ from the one mongoose sends.

use bson::{Bson, Document};

use crate::cast::{self, is_nullish};
use crate::document::{Context, build, to_object};
use crate::error::{CastError, Error};
use crate::schema::{Kind, Model, Path, Schema};

/// Why there is no cast filter.
#[derive(Debug, Clone, PartialEq)]
pub enum Refused {
    /// mongoose refuses the filter.
    Error(Error),
    /// The filter has something which is not modelled here (what).
    NotModelled(&'static str),
}

impl From<CastError> for Refused {
    fn from(error: CastError) -> Self {
        Self::Error(Error::Cast(error))
    }
}

fn other(name: &'static str, message: String) -> Refused {
    Refused::Error(Error::Other { name, message })
}

struct Caster<'m, 'c, 'i> {
    model: &'m str,
    context: &'c mut Context<'i>,
}

impl Caster<'_, '_, '_> {
    fn named(&self, mut error: CastError) -> CastError {
        error.model = Some(self.model.to_owned());
        error
    }

    /// `schematype.castForQuery(null, value)`
    fn value(&mut self, path: &Path, value: &Bson) -> Result<Bson, Refused> {
        // A text is compared with a regular expression as it is (`SchemaString.castForQuery`).
        if matches!(path.kind, Kind::String) && matches!(value, Bson::RegularExpression(_)) {
            return Ok(value.clone());
        }
        match &path.kind {
            Kind::Array(of) => match value {
                Bson::Array(items) => {
                    let mut cast = Vec::with_capacity(items.len());
                    for item in items {
                        if matches!(item, Bson::Document(inner) if inner.contains_key("$elemMatch")) {
                            cast.push(item.clone());
                        } else {
                            cast.push(self.value(of, item)?);
                        }
                    }
                    Ok(Bson::Array(cast))
                }
                other => self.value(of, other),
            },
            Kind::Documents(sub) => match value {
                Bson::Array(items) => {
                    let mut cast = Vec::with_capacity(items.len());
                    for item in items {
                        cast.push(if is_nullish(item) { item.clone() } else { self.sub_document(sub, item)? });
                    }
                    Ok(Bson::Array(cast))
                }
                other if is_nullish(other) => Ok(other.clone()),
                other => self.sub_document(sub, other),
            },
            _ => Ok(cast::scalar(path, value, &path.name).map_err(|error| self.named(error))?),
        }
    }

    /// A value compared with a list of sub documents becomes a sub document.
    fn sub_document(&mut self, sub: &Schema, value: &Bson) -> Result<Bson, Refused> {
        match build(sub, value, self.context, false, true) {
            Ok(built) => Ok(Bson::Document(to_object(sub, &built))),
            Err(_) => Err(Refused::NotModelled("a list of sub documents compared with something which is none")),
        }
    }

    /// `schematype.castForQuery(operator, value)`
    fn operator(&mut self, path: &Path, operator: &str, value: &Bson) -> Result<Bson, Refused> {
        if matches!(path.kind, Kind::Mixed) {
            return Ok(value.clone());
        }
        if matches!(path.kind, Kind::Array(_) | Kind::Documents(_)) {
            return match operator {
                "$exists" => exists(value),
                _ => Err(Refused::NotModelled("an operator on a list")),
            };
        }
        let compares = matches!(path.kind, Kind::String | Kind::Number | Kind::Date | Kind::ObjectId);
        match operator {
            "$eq" | "$ne" => self.value(path, value),
            "$in" | "$nin" | "$all" => {
                let wrapped;
                let items = match value {
                    Bson::Array(items) => items,
                    other => {
                        wrapped = vec![other.clone()];
                        &wrapped
                    }
                };
                let mut cast = Vec::with_capacity(items.len());
                for item in items {
                    cast.push(self.value(path, item)?);
                }
                Ok(Bson::Array(cast))
            }
            "$exists" => exists(value),
            "$gt" | "$gte" | "$lt" | "$lte" if compares => self.value(path, value),
            "$regex" | "$options" if matches!(path.kind, Kind::String) => {
                // The text of the pattern, without the setters of the path.
                let plain = Path { trim: false, ..path.clone() };
                Ok(cast::scalar(&plain, value, &path.name).map_err(|error| self.named(error))?)
            }
            "$not" | "$type" | "$mod" | "$size" | "$elemMatch" => Err(Refused::NotModelled("an operator")),
            // A flag takes the value of any operator for a flag.
            _ if matches!(path.kind, Kind::Boolean) => self.value(path, value),
            _ => Err(match path.kind {
                Kind::String => other("MongooseError", format!("Can't use {operator} with String.")),
                Kind::Number => other("MongooseError", format!("Can't use {operator} with Number.")),
                Kind::Date => other("Error", format!("Can't use {operator} with Date.")),
                _ => other("MongooseError", format!("Can't use {operator}")),
            }),
        }
    }

    fn cast(&mut self, schema: &Schema, filter: &mut Document) -> Result<(), Refused> {
        let keys: Vec<String> = filter.keys().cloned().collect();
        for key in keys.iter().rev() {
            let Some(value) = filter.get(key).cloned() else { continue };
            match key.as_str() {
                "$or" | "$nor" | "$and" => {
                    let Bson::Array(mut branches) = value else {
                        return Err(self.named(CastError::new("Array", value, key)).into());
                    };
                    for index in (0..branches.len()).rev() {
                        let Bson::Document(branch) = &mut branches[index] else {
                            let failed = CastError::new("Object", branches[index].clone(), &format!("{key}.{index}"));
                            return Err(self.named(failed).into());
                        };
                        let had_keys = !branch.is_empty();
                        self.cast(schema, branch)?;
                        if branch.is_empty() && had_keys {
                            branches.remove(index);
                        }
                    }
                    if branches.is_empty() {
                        filter.remove(key);
                    } else {
                        filter.insert(key.clone(), Bson::Array(branches));
                    }
                }
                "$where" | "$expr" | "$text" | "$comment" | "$elemMatch" | "$jsonSchema" => {
                    return Err(Refused::NotModelled("an operator at the top of a filter"));
                }
                _ => {
                    let cast = self.condition(schema, key, &value)?;
                    filter.insert(key.clone(), cast);
                }
            }
        }
        Ok(())
    }

    /// The condition of one path.
    fn condition(&mut self, schema: &Schema, key: &str, value: &Bson) -> Result<Bson, Refused> {
        let Some(path) = schema.path(key) else {
            // A path inside the sub documents of a list is cast by their schema.
            let parts: Vec<&str> = key.split('.').collect();
            for length in (1..parts.len()).rev() {
                let Some(first) = schema.path(&parts[..length].join(".")) else { continue };
                let Kind::Documents(sub) = &first.kind else { return Ok(value.clone()) };
                let rest = parts[length..].join(".");
                let mut remaining = Document::new();
                remaining.insert(rest.clone(), value.clone());
                self.cast(sub, &mut remaining)?;
                return Ok(remaining.remove(&rest).unwrap_or(Bson::Undefined));
            }
            if matches!(value, Bson::Document(inner) if inner.keys().any(|inner_key| inner_key.starts_with("$near") || inner_key.starts_with("$geo") || inner_key == "$within"))
            {
                return Err(Refused::NotModelled("a condition on places"));
            }
            // What the schema does not know stays as it is.
            return Ok(value.clone());
        };
        match value {
            other if is_nullish(other) => Ok(other.clone()),
            Bson::Document(conditions) if conditions.keys().any(|operator| operator.starts_with('$')) => {
                let mut cast = conditions.clone();
                let operators: Vec<String> = conditions.keys().cloned().collect();
                for operator in operators.iter().rev() {
                    let Some(nested) = conditions.get(operator) else { continue };
                    if operator == "$elemMatch" {
                        match (&path.kind, nested) {
                            (Kind::Documents(sub), Bson::Document(inner)) => {
                                let mut inner = inner.clone();
                                self.cast(sub, &mut inner)?;
                                cast.insert(operator.clone(), inner);
                            }
                            (_, nested) if !am_value::js::value::is_truthy(nested) => {}
                            _ => return Err(Refused::NotModelled("$elemMatch on a list of values")),
                        }
                        continue;
                    }
                    let nested = self.operator(path, operator, nested)?;
                    cast.insert(operator.clone(), nested);
                }
                Ok(Bson::Document(cast))
            }
            // A list for a path which holds no list : any of its values.
            Bson::Array(items) if !matches!(path.kind, Kind::Array(_) | Kind::Documents(_)) => {
                let mut cast = Vec::with_capacity(items.len());
                for item in items {
                    cast.push(self.value(path, item)?);
                }
                let mut any = Document::new();
                any.insert("$in", cast);
                Ok(Bson::Document(any))
            }
            other => self.value(path, other),
        }
    }
}

fn exists(value: &Bson) -> Result<Bson, Refused> {
    match value {
        Bson::Boolean(_) => Ok(value.clone()),
        _ => Err(other("Error", "$exists parameter must be a boolean!".to_owned())),
    }
}

/// The filter mongoose sends for the filter a caller gave.
///
/// # Errors
///
/// [`Refused::Error`] with what mongoose says about a filter it refuses; [`Refused::NotModelled`] for a filter
/// with something this module does not cast.
pub fn filter(model: &Model, given: &Document, context: &mut Context<'_>) -> Result<Document, Refused> {
    let mut cast = given.clone();
    Caster { model: &model.name, context }.cast(&model.schema, &mut cast)?;
    Ok(cast)
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    /// A text compared with a regular expression keeps it (`SchemaString.castForQuery`), in a condition of its own
    /// and inside `$or`.
    #[test]
    fn a_regular_expression_on_a_text_is_kept() {
        let Some(model) = crate::model("am_logs") else { panic!("the model of the logs is known") };
        let pattern = am_value::js::value::regex("a\\(b", "i");
        assert!(matches!(pattern, Bson::RegularExpression(_)));
        let given = doc! { "apiUserName": pattern.clone(), "$or": [{ "url": pattern }, { "requestId": "x" }] };
        let mut new_id = bson::oid::ObjectId::new;
        let mut context = Context { now: bson::DateTime::now(), started: bson::DateTime::now(), new_id: &mut new_id };
        let cast = filter(&model, &given, &mut context).ok();
        assert_eq!(cast, Some(given));
    }
}
