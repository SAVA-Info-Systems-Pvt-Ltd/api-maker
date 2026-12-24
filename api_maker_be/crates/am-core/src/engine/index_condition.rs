//! The condition of an index (`where` of `IIndexDefinition`) : the rows it holds. "One open operation per environment" is a
//! unique index on the environment with `where: { status: 'OPEN' }`.
//!
//! A condition is asked for in the words of a `find` : columns with the values they have, all of them joined by *and*. Each
//! database keeps it its own way : a partial index of MongoDB (`partialFilterExpression`) and PostgreSQL (`WHERE`), a unique
//! key with a part more in MySQL and MariaDB. The last two hold only that a value is there once : no query finds rows by such
//! an index.
//!
//! An index takes no values from outside its statement, so they are written into it : texts, numbers, `true`, `false` and
//! `null`, each as its database reads it.

use bson::{Bson, Document};

use am_value::js::value::{as_number, to_text};

/// What a column is compared with.
#[derive(Debug, Clone, PartialEq)]
enum Test {
    /// `=`, `<>`, `<`, `<=`, `>`, `>=`.
    Compared(&'static str, Bson),
    In(Vec<Bson>),
    IsNull,
    IsNotNull,
}

/// A condition : its columns, each with what it is compared with.
#[derive(Debug, Clone, PartialEq)]
pub struct Condition(Vec<(String, Test)>);

/// How a database reads a value which stands in a statement.
#[derive(Debug, Clone, Copy)]
pub struct Values {
    /// A text, with its quotes.
    pub text: fn(&str) -> String,
    /// `true` and `false`.
    pub flags: [&'static str; 2],
}

/// A text between `'`, a quote in it written twice.
#[must_use]
pub fn quoted_text(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

impl Condition {
    /// The condition of a definition.
    ///
    /// # Errors
    ///
    /// What of it an index can not hold, in words for the caller.
    pub fn of(given: &Bson) -> Result<Self, String> {
        let mut found = Vec::new();
        match given {
            Bson::Document(find) if !find.is_empty() => read(find, &mut found)?,
            _ => return Err("The condition (where) of an index is an object, like { status: 'OPEN' }.".to_owned()),
        }
        Ok(Self(found))
    }

    /// The condition as a statement of SQL has it.
    #[must_use]
    pub fn sql(&self, quoted: impl Fn(&str) -> String, values: Values) -> String {
        let value = |value: &Bson| match value {
            Bson::Boolean(flag) => values.flags[usize::from(!flag)].to_owned(),
            Bson::String(text) => (values.text)(text),
            other => to_text(other),
        };
        let one = |(column, test): &(String, Test)| {
            let column = quoted(column);
            match test {
                Test::Compared(sign, given) => format!("{column} {sign} {}", value(given)),
                Test::In(given) => format!("{column} IN ({})", given.iter().map(value).collect::<Vec<_>>().join(", ")),
                Test::IsNull => format!("{column} IS NULL"),
                Test::IsNotNull => format!("{column} IS NOT NULL"),
            }
        };
        self.0.iter().map(one).collect::<Vec<_>>().join(" AND ")
    }
}

fn read(find: &Document, found: &mut Vec<(String, Test)>) -> Result<(), String> {
    for (key, given) in find {
        match (key.as_str(), given) {
            ("$and", Bson::Array(parts)) => {
                for part in parts {
                    match part {
                        Bson::Document(part) => read(part, found)?,
                        _ => return Err("$and of the condition of an index is a list of objects.".to_owned()),
                    }
                }
            }
            (key, _) if key.starts_with('$') => {
                return Err(format!("The condition of an index knows no {key} : its columns are joined by and."));
            }
            (column, Bson::Document(tests)) => {
                for (operator, given) in tests {
                    found.push((column.to_owned(), test(column, operator, given)?));
                }
            }
            (column, given) => found.push((column.to_owned(), test(column, "$eq", given)?)),
        }
    }
    Ok(())
}

fn test(column: &str, operator: &str, given: &Bson) -> Result<Test, String> {
    let is_value = |value: &Bson| match value {
        Bson::String(_) | Bson::Boolean(_) => true,
        other => as_number(other).is_some_and(f64::is_finite),
    };
    let sign = match operator {
        "$eq" => "=",
        "$ne" => "<>",
        "$gt" => ">",
        "$gte" => ">=",
        "$lt" => "<",
        "$lte" => "<=",
        "$in" => match given {
            Bson::Array(values) if !values.is_empty() && values.iter().all(is_value) => {
                return Ok(Test::In(values.clone()));
            }
            _ => {
                return Err(format!(
                    "$in of \"{column}\" in the condition of an index is a list of texts, numbers or booleans."
                ));
            }
        },
        "$exists" => return Ok(if given == &Bson::Boolean(false) { Test::IsNull } else { Test::IsNotNull }),
        other => return Err(format!("The condition of an index knows no {other} (of \"{column}\").")),
    };
    match (sign, given) {
        ("=", Bson::Null) => Ok(Test::IsNull),
        ("<>", Bson::Null) => Ok(Test::IsNotNull),
        (sign, given) if is_value(given) => Ok(Test::Compared(sign, given.clone())),
        _ => Err(format!(
            "\"{column}\" of the condition of an index is compared with a text, a number, true, false or null."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bson::bson;

    fn sql(given: &Bson) -> Result<String, String> {
        let values = Values { text: quoted_text, flags: ["TRUE", "FALSE"] };
        Condition::of(given).map(|condition| condition.sql(|name| format!("\"{name}\""), values))
    }

    #[test]
    fn a_find_is_written_as_the_condition_of_an_index() {
        for (find, wanted) in [
            (bson!({ "status": "OPEN" }), r#""status" = 'OPEN'"#),
            (bson!({ "status": "it's", "deleted_at": Bson::Null }), r#""status" = 'it''s' AND "deleted_at" IS NULL"#),
            (
                bson!({ "total": { "$gt": 5, "$lte": 9.5 }, "paid": true }),
                r#""total" > 5 AND "total" <= 9.5 AND "paid" = TRUE"#,
            ),
            (
                bson!({ "$and": [{ "a": { "$in": ["x", 2, false] } }, { "b": { "$ne": Bson::Null } }] }),
                r#""a" IN ('x', 2, FALSE) AND "b" IS NOT NULL"#,
            ),
            (
                bson!({ "a": { "$exists": true }, "b": { "$exists": false }, "c": { "$ne": "x" } }),
                r#""a" IS NOT NULL AND "b" IS NULL AND "c" <> 'x'"#,
            ),
        ] {
            assert_eq!(sql(&find).as_deref(), Ok(wanted), "{find}");
        }
    }

    #[test]
    fn what_an_index_can_not_hold_is_said() {
        for (find, said) in [
            (bson!({}), "is an object"),
            (bson!("status = 'OPEN'"), "is an object"),
            (bson!({ "$or": [{ "a": 1 }, { "b": 2 }] }), "knows no $or"),
            (bson!({ "$where": "1" }), "knows no $where"),
            (bson!({ "a": { "$regex": "^x" } }), "knows no $regex"),
            (bson!({ "a": { "$in": [] } }), "$in of \"a\""),
            (bson!({ "a": [1, 2] }), "compared with a text"),
            (bson!({ "a": { "$gt": Bson::Null } }), "compared with a text"),
            (bson!({ "$and": [1] }), "list of objects"),
        ] {
            assert!(sql(&find).is_err_and(|error| error.contains(said)), "{find} : {:?}", sql(&find));
        }
    }
}
