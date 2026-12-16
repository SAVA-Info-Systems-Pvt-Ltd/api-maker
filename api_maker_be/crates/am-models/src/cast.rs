//! A value made into what a path holds, the way the schema types of mongoose cast.

use bson::{Bson, oid::ObjectId};

use am_value::js::{date, number, value as js};

use crate::error::{CastError, Reason};
use crate::inspect::inspect;
use crate::schema::{Kind, Path};

/// A JavaScript number as the MongoDB driver of Node.js stores it : a 32 bit integer when it is a whole number
/// in that range, a double otherwise.
#[must_use]
pub fn js_number(value: f64) -> Bson {
    let whole = value.fract() == 0.0 && value >= f64::from(i32::MIN) && value <= f64::from(i32::MAX);
    if whole && !(value == 0.0 && value.is_sign_negative()) {
        #[allow(clippy::cast_possible_truncation)]
        Bson::Int32(value as i32)
    } else {
        Bson::Double(value)
    }
}

/// Whether a value is `null` or `undefined`.
#[must_use]
pub fn is_nullish(value: &Bson) -> bool {
    matches!(value, Bson::Null | Bson::Undefined)
}

/// A value of a path which holds no documents : the setters of the path (`trim`), then the cast.
///
/// # Errors
///
/// The cast error of mongoose. `path` is the name the error carries.
pub fn scalar(schema_path: &Path, value: &Bson, path: &str) -> Result<Bson, CastError> {
    if is_nullish(value) {
        return Ok(value.clone());
    }
    match &schema_path.kind {
        Kind::String => {
            let text = string(value, path)?;
            Ok(match text {
                Bson::String(text) if schema_path.trim && !text.is_empty() => Bson::String(js::trim(&text).to_owned()),
                other => other,
            })
        }
        Kind::Number => number_of(value, path),
        Kind::Boolean => boolean(value, path),
        Kind::Date => date_of(value, path),
        Kind::ObjectId => object_id(value, path),
        Kind::Mixed => Ok(value.clone()),
        Kind::Array(of) => {
            let wrapped;
            let items = match value {
                Bson::Array(items) => items,
                other => {
                    wrapped = vec![other.clone()];
                    &wrapped
                }
            };
            let mut cast = Vec::with_capacity(items.len());
            for (index, item) in items.iter().enumerate() {
                match scalar(of, item, path) {
                    Ok(item) => cast.push(item),
                    Err(error) => {
                        // mongoose hands the error the picture of the whole list instead of the list.
                        let whole = Bson::String(inspect(&Bson::Array(items.clone())));
                        let kind = format!("[{}]", error.kind);
                        return Err(CastError::new(&kind, whole, &format!("{path}.{index}"))
                            .because_of(Reason::Cast(Box::new(error))));
                    }
                }
            }
            Ok(Bson::Array(cast))
        }
        // Sub documents are built where the documents are (`document`).
        Kind::Documents(_) => Ok(value.clone()),
    }
}

/// `castString`
fn string(value: &Bson, path: &str) -> Result<Bson, CastError> {
    Ok(Bson::String(match value {
        Bson::String(text) => text.clone(),
        Bson::Int32(number) => number.to_string(),
        Bson::Int64(number) => number.to_string(),
        Bson::Double(number) => number::number_to_string(*number),
        Bson::Boolean(flag) => flag.to_string(),
        Bson::ObjectId(id) => id.to_hex(),
        Bson::DateTime(moment) => {
            date::to_string(moment.timestamp_millis()).unwrap_or_else(|| "Invalid Date".to_owned())
        }
        // An object with an id of text is its id.
        Bson::Document(document) if matches!(document.get("_id"), Some(Bson::String(_))) => {
            document.get_str("_id").unwrap_or_default().to_owned()
        }
        _ => return Err(CastError::new("string", value.clone(), path)),
    }))
}

/// `castNumber`
fn number_of(value: &Bson, path: &str) -> Result<Bson, CastError> {
    let failed = || CastError::new("Number", value.clone(), path);
    match value {
        Bson::Int32(_) | Bson::Int64(_) => Ok(value.clone()),
        Bson::Double(number) if number.is_nan() => Err(failed()),
        Bson::Double(_) => Ok(value.clone()),
        Bson::String(text) if text.is_empty() => Ok(Bson::Null),
        Bson::String(text) => {
            let number = number::string_to_number(text);
            if number.is_nan() { Err(failed()) } else { Ok(js_number(number)) }
        }
        Bson::Boolean(flag) => Ok(Bson::Int32(i32::from(*flag))),
        Bson::DateTime(moment) => Ok(Bson::Double(moment.timestamp_millis() as f64)),
        _ => Err(failed()),
    }
}

/// `castBoolean`
fn boolean(value: &Bson, path: &str) -> Result<Bson, CastError> {
    let as_number = match value {
        Bson::Int32(number) => Some(f64::from(*number)),
        Bson::Double(number) => Some(*number),
        _ => None,
    };
    let flag = match value {
        Bson::Boolean(flag) => Some(*flag),
        Bson::String(text) => match text.as_str() {
            "true" | "1" | "yes" => Some(true),
            "false" | "0" | "no" => Some(false),
            _ => None,
        },
        _ if as_number == Some(1.0) => Some(true),
        _ if as_number == Some(0.0) => Some(false),
        _ => None,
    };
    flag.map(Bson::Boolean).ok_or_else(|| {
        // The cast itself fails without knowing the path, and the schema type tells it again with the path.
        let inner = CastError::new("boolean", value.clone(), "undefined");
        CastError::new("Boolean", value.clone(), path).because_of(Reason::Cast(Box::new(inner)))
    })
}

/// `castDate`
fn date_of(value: &Bson, path: &str) -> Result<Bson, CastError> {
    let failed = || CastError::new("date", value.clone(), path);
    let millis = match value {
        Bson::DateTime(_) => return Ok(value.clone()),
        Bson::String(text) if text.is_empty() => return Ok(Bson::Null),
        Bson::Boolean(_) => return Err(failed()),
        Bson::Int32(number) => Some(f64::from(*number)),
        Bson::Int64(number) => Some(*number as f64),
        Bson::Double(number) => Some(*number),
        Bson::String(text) => {
            let number = number::string_to_number(text);
            // Text of milliseconds, beyond what could be a year.
            if !number.is_nan() && (number >= 275_761.0 || number < -271_820.0) {
                Some(number)
            } else {
                date_text(text)
            }
        }
        // `new Date(list)` reads the text of the list.
        Bson::Array(items) => {
            let texts: Vec<String> = items.iter().map(js::to_text).collect();
            date_text(&texts.join(","))
        }
        _ => None,
    };
    let millis = millis.map(f64::trunc).filter(|millis| millis.abs() <= date::MAX_TIME as f64).ok_or_else(failed)?;
    #[allow(clippy::cast_possible_truncation)]
    Ok(Bson::DateTime(bson::DateTime::from_millis(millis as i64)))
}

/// `new Date(text)` : the forms APIs get, and a bare number the way V8 reads one (a month of 2001, or a year).
fn date_text(text: &str) -> Option<f64> {
    if let Some(millis) = date::parse(text) {
        return Some(millis as f64);
    }
    let trimmed = js::trim(text);
    if trimmed.is_empty() || trimmed.len() > 6 || !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let number: i64 = trimmed.parse().ok()?;
    let local = match number {
        0 => date::date_of_parts(2000, 0, 1),
        1..=12 => date::date_of_parts(2001, number - 1, 1),
        13..=31 => return None,
        32..=49 => date::date_of_parts(2000 + number, 0, 1),
        50..=99 => date::date_of_parts(1900 + number, 0, 1),
        _ => date::date_of_parts(number, 0, 1),
    };
    Some(date::local_to_utc(local) as f64)
}

/// `castObjectId`
fn object_id(value: &Bson, path: &str) -> Result<Bson, CastError> {
    let failed = || CastError::new("ObjectId", value.clone(), path);
    let of_text =
        |text: &str| -> Option<ObjectId> { (text.len() == 24).then(|| ObjectId::parse_str(text).ok()).flatten() };
    match value {
        Bson::ObjectId(_) => Ok(value.clone()),
        Bson::String(text) => of_text(text).map(Bson::ObjectId).ok_or_else(failed),
        // An object with an id is its id.
        Bson::Document(document) => match document.get("_id") {
            Some(Bson::ObjectId(id)) => Ok(Bson::ObjectId(*id)),
            Some(Bson::String(text)) => of_text(text).map(Bson::ObjectId).ok_or_else(failed),
            _ => Err(failed()),
        },
        // A list is read by its text : one id alone in a list is that id.
        Bson::Array(items) => {
            let texts: Vec<String> = items.iter().map(js::to_text).collect();
            of_text(&texts.join(",")).map(Bson::ObjectId).ok_or_else(failed)
        }
        _ => Err(failed()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::Default;
    use bson::bson;

    fn path_of(kind: Kind, trim: bool) -> Path {
        Path {
            name: "p".to_owned(),
            parts: vec!["p".to_owned()],
            kind,
            required: None,
            trim,
            default: Default::None,
            immutable: false,
        }
    }

    #[test]
    fn texts_are_made_of_what_has_a_text() {
        let path = path_of(Kind::String, true);
        assert_eq!(scalar(&path, &bson!("  padded  "), "p"), Ok(bson!("padded")));
        assert_eq!(scalar(&path, &bson!(-1.5), "p"), Ok(bson!("-1.5")));
        assert_eq!(scalar(&path, &bson!(1e21), "p"), Ok(bson!("1e+21")));
        assert_eq!(scalar(&path, &bson!(false), "p"), Ok(bson!("false")));
        assert_eq!(scalar(&path, &Bson::Null, "p"), Ok(Bson::Null));
        assert!(scalar(&path, &bson!([1]), "p").is_err());
        assert!(scalar(&path, &bson!({"x": 1}), "p").is_err());
    }

    #[test]
    fn numbers_flags_and_ids() {
        let number = path_of(Kind::Number, false);
        assert_eq!(scalar(&number, &bson!("12"), "p"), Ok(bson!(12)));
        assert_eq!(scalar(&number, &bson!("1e3"), "p"), Ok(bson!(1000)));
        assert_eq!(scalar(&number, &bson!("-0.5"), "p"), Ok(bson!(-0.5)));
        assert_eq!(scalar(&number, &bson!(""), "p"), Ok(Bson::Null));
        assert_eq!(scalar(&number, &bson!(true), "p"), Ok(bson!(1)));
        assert!(scalar(&number, &bson!("abc"), "p").is_err());

        let flag = path_of(Kind::Boolean, false);
        assert_eq!(scalar(&flag, &bson!("yes"), "p"), Ok(bson!(true)));
        assert_eq!(scalar(&flag, &bson!(0), "p"), Ok(bson!(false)));
        assert!(scalar(&flag, &bson!("12"), "p").is_err());

        let id = path_of(Kind::ObjectId, false);
        assert!(scalar(&id, &bson!("507f1f77bcf86cd799439011"), "p").is_ok());
        assert!(scalar(&id, &bson!("zzzzzzzzzzzz"), "p").is_err());
        assert!(scalar(&id, &bson!(12), "p").is_err());
    }

    #[test]
    fn lists_name_the_item_which_does_not_fit() {
        let list = path_of(Kind::Array(Box::new(path_of(Kind::String, false))), false);
        assert_eq!(scalar(&list, &bson!(["a", 1]), "p"), Ok(bson!(["a", "1"])));
        assert_eq!(scalar(&list, &bson!("alone"), "p"), Ok(bson!(["alone"])));
        let error = scalar(&list, &bson!([[1]]), "groupNames").expect_err("a list in a list of texts");
        assert_eq!(
            error.message(),
            "Cast to [string] failed for value \"[ [ 1 ] ]\" (type string) at path \"groupNames.0\" because of \"CastError\""
        );
    }
}
