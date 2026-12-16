//! A query with its nested objects written as paths (`MakeFlatObjectForQuery`).
//!
//! `{ address: { city: "Pune" } }` asks for a row whose `address` is exactly that object. The APIs of a table with
//! a schema mean the column `address.city`, so the query is made flat first : `{ "address.city": "Pune" }`.
//! Operators (`$gt`, `$in`, `$or`, ...) are no columns and stay where they are, and so does what an operator is
//! given which is no query of columns : an expression (`$expr`), a schema (`$jsonSchema`), a search (`$text`).

use bson::{Bson, Document, doc};

use crate::error::{Outcome, Thrown};

/// The flat form of a query. The query itself is changed on the way, as the Node.js backend changes it : the
/// objects below its operators are made flat in place.
///
/// With `strict`, a list which mixes objects and plain values is refused.
///
/// # Errors
///
/// An error for the client, for such a list.
pub fn flatten(query: &mut Bson, strict: bool) -> Outcome<Document> {
    let mut flat = Document::new();
    let mut prefix: Vec<String> = Vec::new();
    process(&mut flat, query, &mut prefix, strict, 0)?;
    Ok(flat)
}

/// [`process`] one level further down : where it is, or where there is room for it ([`crate::room`]). A query nests
/// as deep as JSON is read, each level takes a piece of the stack, and not every thread which makes a query flat has
/// the stack of a worker.
fn deeper(flat: &mut Document, query: &mut Bson, prefix: &mut Vec<String>, strict: bool, depth: usize) -> Outcome<()> {
    crate::room::at(depth + 1, || process(flat, query, prefix, strict, depth + 1)).unwrap_or_else(|error| {
        Err(Thrown::exception(format!("The query nests deep, and the system gives no thread to read it on : {error}")))
    })
}

/// Whether a key is an operator : MongoDB allows no column to start with `$`.
#[must_use]
pub fn is_operator(key: &str) -> bool {
    key.starts_with('$')
}

/// Whether all keys of an object are operators. An object without keys has only operators.
#[must_use]
pub fn are_operators(object: &Document) -> bool {
    object.keys().all(|key| is_operator(key))
}

/// `$and`, `$or` and `$nor` : the operators whose value is a list of queries.
#[must_use]
pub fn is_logical(key: &str) -> bool {
    key == "$and" || key == "$or" || key == "$nor"
}

/// The operators which are asked of the row as a whole, with what is no query of columns : it is handed on as
/// it is.
fn is_whole(key: &str) -> bool {
    matches!(key, "$expr" | "$jsonSchema" | "$text" | "$where" | "$comment")
}

/// What JavaScript calls an object, besides the id of MongoDB : an object, a list, a date, a regular expression.
/// The last two have no keys of their own.
fn is_object(value: &Bson) -> bool {
    matches!(value, Bson::Document(_) | Bson::Array(_) | Bson::DateTime(_) | Bson::RegularExpression(_))
}

/// The path of a key below the prefix.
fn path_of(prefix: &[String], key: &str) -> String {
    if prefix.is_empty() {
        return key.to_owned();
    }
    let mut path = prefix.join(".");
    path.push('.');
    path.push_str(key);
    path
}

/// The keys of what JavaScript iterates as an object : the names of an object, the positions of a list.
fn keys_of(query: &Bson) -> Vec<String> {
    match query {
        Bson::Document(object) => object.keys().cloned().collect(),
        Bson::Array(items) => (0..items.len()).map(|index| index.to_string()).collect(),
        _ => Vec::new(),
    }
}

fn value_mut<'a>(query: &'a mut Bson, key: &str) -> Option<&'a mut Bson> {
    match query {
        Bson::Document(object) => object.get_mut(key),
        Bson::Array(items) => items.get_mut(key.parse::<usize>().ok()?),
        _ => None,
    }
}

fn process(flat: &mut Document, query: &mut Bson, prefix: &mut Vec<String>, strict: bool, depth: usize) -> Outcome<()> {
    // An operator with a plain value stands for the whole object it is in. That object is still changed while
    // its other keys are read, so it is written when all of them were.
    let mut whole_at: Option<String> = None;

    for key in keys_of(query) {
        let operator = is_operator(&key);
        let Some(value) = value_mut(query, &key) else { continue };
        if operator && is_whole(&key) {
            flat.insert(path_of(prefix, &key), value.clone());
            continue;
        }

        match value {
            Bson::Array(items) if !items.is_empty() => {
                let mut all_plain = true;
                let mut all_objects = true;
                for item in items.iter_mut() {
                    if is_object(item) {
                        all_plain = false;
                        let mut flat_item = Document::new();
                        if operator {
                            deeper(&mut flat_item, item, prefix, strict, depth)?;
                            *item = Bson::Document(flat_item);
                        } else {
                            prefix.push(key.clone());
                            let processed = deeper(&mut flat_item, item, prefix, strict, depth);
                            prefix.pop();
                            processed?;
                            flat.extend(flat_item);
                        }
                    } else {
                        all_objects = false;
                    }
                }
                if operator || all_plain {
                    flat.insert(path_of(prefix, &key), value.clone());
                } else if strict && !all_objects {
                    let field = path_of(prefix, &key);
                    return Err(Thrown::Errors(vec![doc! {
                        "message": format!("All data types of array are not same for field '{field}'."),
                    }]));
                }
            }
            Bson::Array(_) => {
                flat.insert(path_of(prefix, &key), value.clone());
            }
            Bson::Document(object) if !object.is_empty() => {
                if are_operators(object) {
                    // `{ $in: [{ a: { b: 1 } }] }` : the objects of a list below an operator are made flat too.
                    // A date and a regular expression are values : they stay what they are.
                    for (_, operand) in object.iter_mut() {
                        let Bson::Array(items) = operand else { continue };
                        for item in items.iter_mut() {
                            if matches!(item, Bson::Document(_)) {
                                let mut flat_item = Document::new();
                                deeper(&mut flat_item, item, &mut Vec::new(), strict, depth)?;
                                *item = Bson::Document(flat_item);
                            }
                        }
                    }
                    flat.insert(path_of(prefix, &key), value.clone());
                } else if operator {
                    // What an operator is given is no column with columns below it : `$elemMatch` with the
                    // query of the items of a list, among the items of `$all`.
                    flat.insert(path_of(prefix, &key), value.clone());
                } else {
                    prefix.push(key.clone());
                    let processed = deeper(flat, value, prefix, strict, depth);
                    prefix.pop();
                    processed?;
                }
            }
            // An empty object, a date, a regular expression : values of their own.
            Bson::Document(_) | Bson::DateTime(_) | Bson::RegularExpression(_) => {
                flat.insert(path_of(prefix, &key), value.clone());
            }
            _ => {
                if operator {
                    let path = prefix.join(".");
                    if !flat.contains_key(&path) {
                        flat.insert(path.clone(), Bson::Null); // keeps the place the key gets in JavaScript.
                    }
                    whole_at = Some(path);
                } else {
                    flat.insert(path_of(prefix, &key), value.clone());
                }
            }
        }
    }

    if let Some(path) = whole_at {
        flat.insert(path, query.clone());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use bson::{bson, oid::ObjectId};

    use super::*;

    fn flat(mut query: Bson) -> Bson {
        Bson::Document(flatten(&mut query, true).expect("a valid query"))
    }

    #[test]
    fn nested_objects_become_paths() {
        assert_eq!(
            flat(bson!({ "name": "a", "address": { "city": "Pune", "geo": { "lat": 1 } }, "n": null })),
            bson!({ "name": "a", "address.city": "Pune", "address.geo.lat": 1, "n": null })
        );
        assert_eq!(flat(bson!({})), bson!({}));
        assert_eq!(flat(bson!(null)), bson!({}));
    }

    #[test]
    fn operators_stay_where_they_are() {
        assert_eq!(
            flat(bson!({ "age": { "$gt": 5, "$lt": 9 }, "a": { "b": { "$in": [1, 2] } } })),
            bson!({ "age": { "$gt": 5, "$lt": 9 }, "a.b": { "$in": [1, 2] } })
        );
        assert_eq!(
            flat(bson!({ "$or": [{ "a": { "b": 1 } }, { "c": 2 }], "d": { "e": 3 } })),
            bson!({ "$or": [{ "a.b": 1 }, { "c": 2 }], "d.e": 3 })
        );
        // Objects of a list below an operator are flat on their own : they do not get the path of the column.
        assert_eq!(
            flat(bson!({ "tags": { "$elemMatch": { "a": { "b": 1 } }, "$in": [{ "x": { "y": 1 } }, 5] } })),
            bson!({ "tags": { "$elemMatch": { "a": { "b": 1 } }, "$in": [{ "x.y": 1 }, 5] } })
        );
    }

    #[test]
    fn an_operator_next_to_columns_stands_for_the_whole_object() {
        assert_eq!(flat(bson!({ "a": { "$gt": 5, "b": 1 } })), bson!({ "a": { "$gt": 5, "b": 1 }, "a.b": 1 }));
        // As the Node.js backend has it, for an operator MongoDB does not have.
        assert_eq!(flat(bson!({ "$unknown": "x", "a": 1 })), bson!({ "": { "$unknown": "x", "a": 1 }, "a": 1 }));
    }

    #[test]
    fn nor_is_a_list_of_queries_like_and_and_or() {
        assert!(is_logical("$and") && is_logical("$or") && is_logical("$nor"));
        assert!(!is_logical("$not") && !is_logical("$in") && !is_logical("nor"));
        assert_eq!(
            flat(bson!({ "$nor": [{ "a": { "b": 1 } }, { "c": { "$gt": 2 } }], "d": { "e": 3 } })),
            bson!({ "$nor": [{ "a.b": 1 }, { "c": { "$gt": 2 } }], "d.e": 3 })
        );
        assert_eq!(
            flat(
                bson!({ "$and": [{ "$or": [{ "a": { "b": 1 } }, { "$nor": [{ "c": { "d": 2 } }] }] }, { "e": { "f": 3 } }] })
            ),
            bson!({ "$and": [{ "$or": [{ "a.b": 1 }, { "$nor": [{ "c.d": 2 }] }] }, { "e.f": 3 }] })
        );
    }

    #[test]
    fn what_is_asked_of_the_row_as_a_whole_is_handed_on_as_it_is() {
        // An expression, a schema and a search hold objects which are no columns.
        let expression =
            bson!({ "$cond": { "if": { "$gt": ["$a.b", 5] }, "then": { "x": { "y": 1 } }, "else": false } });
        let schema = bson!({ "required": ["name"], "properties": { "address": { "bsonType": "object" } } });
        let query = bson!({
            "$expr": expression.clone(), "$jsonSchema": schema.clone(), "$text": { "$search": "coffee", "$language": "en" },
            "$where": "this.a > this.b", "$comment": "why", "a": { "b": 1 },
        });
        assert_eq!(
            flat(query),
            bson!({
                "$expr": expression.clone(), "$jsonSchema": schema, "$text": { "$search": "coffee", "$language": "en" },
                "$where": "this.a > this.b", "$comment": "why", "a.b": 1,
            })
        );
        // Among the queries of a list too.
        assert_eq!(
            flat(bson!({ "$or": [{ "$expr": expression.clone(), "a": { "b": 1 } }, { "$comment": "x", "c": 2 }] })),
            bson!({ "$or": [{ "$expr": expression, "a.b": 1 }, { "$comment": "x", "c": 2 }] })
        );
    }

    #[test]
    fn an_object_an_operator_is_given_is_no_column() {
        // `$elemMatch` among the items of `$all` : the query of an item stays where it is.
        let all = bson!({ "orders": { "$all": [{ "$elemMatch": { "qty": { "$gt": 5 }, "item": { "name": "x" } } }, { "$elemMatch": { "qty": 1 } }] } });
        assert_eq!(flat(all.clone()), all);
        // Places : what `$geoWithin` and `$near` are given.
        let near = bson!({ "address": { "geo": { "$near": { "$geometry": { "type": "Point", "coordinates": [1, 2] }, "$maxDistance": 5 } } } });
        assert_eq!(
            flat(near),
            bson!({ "address.geo": { "$near": { "$geometry": { "type": "Point", "coordinates": [1, 2] }, "$maxDistance": 5 } } })
        );
        let within = bson!({ "geo": { "$geoWithin": { "$centerSphere": [[1, 2], 0.5] } }, "box": { "$geoWithin": { "$box": [[0, 0], [9, 9]] } } });
        assert_eq!(flat(within.clone()), within);
        // `$or` with an object in the place of its list stays what it is, to be refused as that.
        assert_eq!(flat(bson!({ "$or": { "a": { "b": 1 } } })), bson!({ "$or": { "a": { "b": 1 } } }));
    }

    #[test]
    fn lists_are_values_or_objects_of_the_same_column() {
        assert_eq!(flat(bson!({ "tags": ["a", "b"], "none": [] })), bson!({ "tags": ["a", "b"], "none": [] }));
        assert_eq!(
            flat(bson!({ "orders": [{ "qty": 1 }, { "item": { "name": "x" } }] })),
            bson!({ "orders.qty": 1, "orders.item.name": "x" })
        );
        let id = ObjectId::parse_str("60ae24c8c37cd955cc144162").expect("an id");
        assert_eq!(flat(bson!({ "ids": [id, id] })), bson!({ "ids": [id, id] }));

        let mut mixed = bson!({ "a": { "list": [{ "x": 1 }, 5] } });
        let Err(Thrown::Errors(errors)) = flatten(&mut mixed, true) else { panic!("refused") };
        assert_eq!(errors[0].get_str("message").ok(), Some("All data types of array are not same for field 'a.list'."));
        let mut mixed = bson!({ "list": [{ "x": 1 }, 5] });
        assert_eq!(flatten(&mut mixed, false).expect("allowed"), doc! { "list.x": 1 });
    }

    #[test]
    fn dates_and_regular_expressions_are_objects_without_keys() {
        let date = bson::DateTime::from_millis(0);
        let regex = am_value::js::value::regex("^a", "i");
        assert_eq!(
            flat(bson!({ "created": date, "name": regex.clone(), "at": { "$gte": date } })),
            bson!({ "created": date, "name": regex.clone(), "at": { "$gte": date } })
        );
        // In a list below an operator they are values, as the code of an account writes them.
        assert_eq!(flat(bson!({ "at": { "$in": [date, 5] } })), bson!({ "at": { "$in": [date, 5] } }));
        assert_eq!(
            flat(bson!({ "name": { "$in": [regex.clone(), "x"], "$nin": [regex.clone()] }, "at": { "$all": [date] } })),
            bson!({ "name": { "$in": [regex.clone(), "x"], "$nin": [regex] }, "at": { "$all": [date] } })
        );
        // As the Node.js backend has it : in the list of a column they are objects without columns.
        assert_eq!(flat(bson!({ "at": [date] })), bson!({}));
    }
}
