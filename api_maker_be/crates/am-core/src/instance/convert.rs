//! Values of a query which say what they are by how they look.
//!
//! Without a schema nothing says that `"60ae24c8c37cd955cc144162"` is an id and `"2024-02-29T10:20:30.000Z"` a
//! date : MongoDB would compare them as texts and find nothing. The Node.js backend takes a text of 24 characters
//! for an id when it is one, else for a date when it is one (`FindObjectIdAndConvert`), and the value of `$regex`
//! for a regular expression.
//!
//! `$like` takes the pattern of `LIKE` an SQL database takes. MongoDB has no `LIKE` : it is asked with the regular
//! expression which matches the same texts ([`like_of`]), so that a filter finds the same rows in every database.

use am_value::js::date;
use am_value::js::value::{is_truthy, js_regex, regex};
use bson::{Bson, Document};

use super::schema::object_id;

/// Converts the ids, dates and regular expressions of a query in place.
pub fn ids_dates_and_regexes(value: &mut Bson) {
    match value {
        Bson::Array(items) => {
            for item in items {
                match item {
                    Bson::String(text) => {
                        if let Some(converted) = id_or_date(text) {
                            *item = converted;
                        }
                    }
                    Bson::Document(_) | Bson::Array(_) => ids_dates_and_regexes(item),
                    _ => {}
                }
            }
        }
        Bson::Document(object) => {
            let mut like = false;
            for (key, value) in object.iter_mut() {
                if !is_truthy(value) {
                    continue;
                }
                if key == "$regex" || key == "$like" {
                    // A regular expression of the code of an account is one already.
                    if !matches!(value, Bson::RegularExpression(_)) {
                        let pattern = if key == "$like" { like_of(value) } else { regex_of(value) };
                        *value = pattern.unwrap_or(Bson::Undefined);
                    }
                    like |= key == "$like";
                } else if key == "$text" || key == "$comment" || key == "$where" {
                    // Words for MongoDB : a search of 24 letters is no id.
                } else {
                    match value {
                        Bson::String(text) => {
                            if let Some(converted) = id_or_date(text) {
                                *value = converted;
                            }
                        }
                        Bson::Document(_) | Bson::Array(_) => ids_dates_and_regexes(value),
                        _ => {}
                    }
                }
            }
            // `$like` is the word of API Maker for a pattern : MongoDB knows the regular expression it became
            // as `$regex`.
            if like && let Some(pattern) = object.remove("$like") {
                add_pattern(object, pattern);
            }
            options_in_one_place(object);
        }
        _ => {}
    }
}

/// Takes the values of the conditions a stage holds for what they look like, at any depth : the pipelines of `$lookup`, `$unionWith`
/// and `$facet`, and the conditions `$geoNear`, `$graphLookup` and a search have of their own. (The one of a `$match` of the
/// pipeline itself is the caller's to convert : [`super::read::aggregate`].)
///
/// A text which reads as an id stands for the id and for the text here : what an inner pipeline compares is often a reference
/// which is kept as a text.
pub fn conditions_inside(stage: &mut Document) {
    fn of_pipeline(stages: Option<&mut Bson>) {
        for stage in stages.and_then(Bson::as_array_mut).into_iter().flatten().filter_map(Bson::as_document_mut) {
            if let Some(Bson::Document(condition)) = stage.get_mut("$match") {
                ids_as_both_and_dates(condition);
            }
            conditions_inside(stage);
        }
    }
    for (name, given) in stage.iter_mut() {
        let Bson::Document(given) = given else { continue };
        match name.as_str() {
            "$lookup" | "$unionWith" => of_pipeline(given.get_mut("pipeline")),
            "$facet" => given.iter_mut().for_each(|(_, pipeline)| of_pipeline(Some(pipeline))),
            "$geoNear" | "$graphLookup" | "$vectorSearch" => {
                for name in ["query", "restrictSearchWithMatch", "filter", "parentFilter"] {
                    if let Some(Bson::Document(condition)) = given.get_mut(name) {
                        ids_as_both_and_dates(condition);
                    }
                }
            }
            "$rankFusion" | "$scoreFusion" => {
                let pipelines = given.get_document_mut("input").and_then(|input| input.get_document_mut("pipelines"));
                if let Ok(pipelines) = pipelines {
                    pipelines.iter_mut().for_each(|(_, pipeline)| of_pipeline(Some(pipeline)));
                }
            }
            _ => {}
        }
    }
}

/// The values of a condition as what they look like : a date, a regular expression, and for a text which reads as an id both of
/// them.
fn ids_as_both_and_dates(find: &mut Document) {
    let both = |text: &str| object_id(text).map(|id| vec![Bson::from(text), Bson::ObjectId(id)]);
    /// A list with the ids its texts read as next to them, and its dates.
    fn listed(items: &mut Vec<Bson>) {
        let ids: Vec<Bson> =
            items.iter().filter_map(|item| item.as_str().and_then(object_id)).map(Bson::ObjectId).collect();
        for item in items.iter_mut() {
            match item {
                Bson::String(text) if object_id(text).is_none() => {
                    if let Some(date) = id_or_date(text) {
                        *item = date;
                    }
                }
                Bson::Document(inner) => ids_as_both_and_dates(inner),
                _ => {}
            }
        }
        for id in ids {
            if !items.contains(&id) {
                items.push(id);
            }
        }
    }
    for (key, value) in find.iter_mut() {
        match value {
            Bson::Array(items) if matches!(key.as_str(), "$and" | "$or" | "$nor") => {
                items.iter_mut().filter_map(Bson::as_document_mut).for_each(ids_as_both_and_dates);
            }
            Bson::Array(items) if key == "$in" || key == "$nin" => listed(items),
            Bson::String(text) if !key.starts_with('$') => {
                if let Some(both) = both(text) {
                    *value = bson::bson!({ "$in": both });
                } else if let Some(date) = id_or_date(text) {
                    *value = date;
                }
            }
            Bson::Document(operators) if !key.starts_with('$') || key == "$not" || key == "$elemMatch" => {
                for (operator, with_both) in [("$eq", "$in"), ("$ne", "$nin")] {
                    let is_free = !operators.contains_key(with_both);
                    if let Some(both) = operators.get_str(operator).ok().and_then(both).filter(|_| is_free) {
                        operators.remove(operator);
                        operators.insert(with_both, both);
                    }
                }
                ids_as_both_and_dates(operators);
            }
            // What is left is a value of an operator : `$gte`, `$like`, a list of `$all`.
            _ if key.starts_with('$') => {
                let mut one = Bson::Document(Document::from_iter([(key.clone(), std::mem::take(value))]));
                ids_dates_and_regexes(&mut one);
                // (`$like` is `$regex` for MongoDB : put right below.)
                *value = match one {
                    Bson::Document(mut one) => one.remove(key).or_else(|| one.remove("$regex")).unwrap_or(Bson::Null),
                    other => other,
                };
            }
            _ => {}
        }
    }
    if let Some(pattern) = find.remove("$like") {
        add_pattern(find, pattern);
    }
    options_in_one_place(find);
}

/// Puts the regular expression a `$like` became into the operators of its column. MongoDB takes one `$regex` for a column :
/// beside one of the caller it goes to `$all`, whose list asks for every one of its expressions.
pub(super) fn add_pattern(operators: &mut Document, pattern: Bson) {
    if !operators.contains_key("$regex") {
        operators.insert("$regex", pattern);
        return;
    }
    match operators.get_mut("$all") {
        None => drop(operators.insert("$all", vec![pattern])),
        Some(Bson::Array(all)) => all.push(pattern),
        // MongoDB refuses the query for it.
        Some(_) => {}
    }
}

/// A regular expression with options of its own (`%jo%` is `/jo/is`) and `$options` beside it : MongoDB takes them in one place
/// only. All of them are the ones of the expression then.
pub(super) fn options_in_one_place(object: &mut Document) {
    let (Some(Bson::RegularExpression(expression)), Some(Bson::String(beside))) =
        (object.get("$regex"), object.get("$options"))
    else {
        return;
    };
    let own = expression.options.as_str();
    if own.is_empty() {
        return;
    }
    let mut letters: Vec<char> = own.chars().chain(beside.chars()).collect();
    letters.sort_unstable();
    letters.dedup();
    let all = regex(expression.pattern.as_str(), &letters.into_iter().collect::<String>());
    object.insert("$regex", all);
    object.remove("$options");
}

/// A text of 24 characters as the id or the date it writes.
fn id_or_date(text: &str) -> Option<Bson> {
    if text.chars().count() != 24 {
        return None;
    }
    if let Some(id) = object_id(text) {
        return Some(Bson::ObjectId(id));
    }
    date::parse(text).map(|millis| Bson::DateTime(bson::DateTime::from_millis(millis)))
}

/// A regular expression written as a text (`RegexUtils.getRegexFromString`) : a text with `%` at an end is the
/// pattern of `LIKE` it is for an SQL database ([`like_of`]), and anything else is the expression itself, as `abc`
/// or as `/abc/i`. `None` when it is not a text or not an expression.
#[must_use]
pub fn regex_of(value: &Bson) -> Option<Bson> {
    let Bson::String(text) = value else { return None };
    if text.is_empty() {
        return None;
    }
    if text.starts_with('%') || text.ends_with('%') {
        return like_of(value);
    }
    let (pattern, flags) = split_literal(text);
    // JavaScript refuses flags it does not know, and expressions which are none : the value stays undefined then.
    if !flags.chars().all(|flag| "dgimsuvy".contains(flag)) || regress::Regex::with_flags(pattern, flags).is_err() {
        return None;
    }
    Some(js_regex(pattern, flags))
}

/// A pattern of `LIKE` as the regular expression which matches the same texts : `%` is any text, `_` is any one
/// character, and every other character is itself, as `%` and `_` are behind a backslash (`50\%`). The pattern says
/// what the whole value is, as it does for an SQL database : `Bob%` starts with it, `%Bob` ends with it, `%Bob%`
/// holds it, and `Bob` is it. Capitals do not matter, as most collations of an SQL database have it. `None` when it
/// is no text, or an empty one.
///
/// The Node.js backend had the two ends the other way round (`Bob%` ended with `Bob`), and took what stands
/// between them for a regular expression.
#[must_use]
pub fn like_of(value: &Bson) -> Option<Bson> {
    let Bson::String(pattern) = value else { return None };
    if pattern.is_empty() {
        return None;
    }
    // `i` : capitals do not matter. `s` : `%` and `_` match the end of a line too.
    Some(regex(&am_sql::regex_of_like(pattern), "is"))
}

/// The `regex-parser` package : `/body/flags`, or the whole text as the body.
fn split_literal(text: &str) -> (&str, &str) {
    if let Some(inner) = text.strip_prefix('/')
        && let Some(end) = inner.rfind('/')
        && end > 0
    {
        let after = &inner[end + 1..];
        let flags = &after[..after.bytes().take_while(u8::is_ascii_alphabetic).count()];
        // Flags it does not know, or one written twice : the whole text is the expression.
        let known = flags.chars().all(|flag| "gmixXsuUAJ".contains(flag));
        let repeated = flags.char_indices().any(|(index, flag)| flags[..index].contains(flag));
        if flags.is_empty() || (known && !repeated) {
            return (&inner[..end], flags);
        }
    }
    (text, "")
}

#[cfg(test)]
mod tests {
    use am_value::js::value::to_text;
    use bson::{bson, oid::ObjectId};

    use super::*;

    #[test]
    fn texts_of_24_characters_are_ids_or_dates() {
        let id = ObjectId::parse_str("60ae24c8c37cd955cc144162").expect("an id");
        let mut query = bson!({
            "_id": "60ae24c8c37cd955cc144162",
            "created": { "$gte": "2024-02-29T10:20:30.000Z" },
            "name": "exactly twenty four char",
            "short": "60ae24c8",
            "list": { "$in": ["60ae24c8c37cd955cc144162", "x", 5] },
            "$or": [{ "ref": "60ae24c8c37cd955cc144162" }],
            "zero": 0,
        });
        ids_dates_and_regexes(&mut query);
        assert_eq!(
            query,
            bson!({
                "_id": id,
                "created": { "$gte": bson::DateTime::from_millis(1_709_202_030_000) },
                "name": "exactly twenty four char",
                "short": "60ae24c8",
                "list": { "$in": [id, "x", 5] },
                "$or": [{ "ref": id }],
                "zero": 0,
            })
        );
    }

    #[test]
    fn what_mongodb_is_told_in_words_and_what_is_a_regular_expression_already_stay() {
        // A regular expression of the code of an account : it is one, with the options it has and the ones beside it.
        let regex = am_value::js::value::regex("^jo", "i");
        let mut query = bson!({
            "name": { "$regex": regex.clone(), "$options": "m" },
            "city": { "$not": { "$regex": "^pu" } },
            "tag": { "$in": [regex.clone(), "60ae24c8c37cd955cc144162"] },
        });
        ids_dates_and_regexes(&mut query);
        let id = ObjectId::parse_str("60ae24c8c37cd955cc144162").expect("an id");
        assert_eq!(
            query,
            bson!({
                "name": { "$regex": am_value::js::value::regex("^jo", "im") },
                "city": { "$not": { "$regex": js_regex("^pu", "") } },
                "tag": { "$in": [regex, id] },
            })
        );
        // A search, a comment and code of 24 letters are no ids and no dates.
        let words = bson!({
            "$text": { "$search": "60ae24c8c37cd955cc144162", "$language": "en" },
            "$comment": "2024-02-29T10:20:30.000Z",
            "$where": "this.a.length == 24.0",
            "ref": "60ae24c8c37cd955cc144162",
        });
        let mut query = words.clone();
        ids_dates_and_regexes(&mut query);
        let mut expected = words;
        expected.as_document_mut().expect("an object").insert("ref", id);
        assert_eq!(query, expected);
        // Everything else MongoDB has is handed on as it is.
        let as_it_is = bson!({
            "$nor": [{ "n": { "$mod": [4, 0] } }, { "tags": { "$all": ["a", "b"], "$size": 2 } }],
            "n": { "$exists": true, "$type": ["int", "double"], "$bitsAllSet": [1, 5], "$not": { "$gt": 5 } },
            "items": { "$elemMatch": { "qty": { "$gte": 2 }, "$or": [{ "sku": "x" }, { "sku": null }] } },
            "$expr": { "$gt": ["$spent", "$budget"] },
            "$jsonSchema": { "required": ["n"] },
            "place": { "$geoWithin": { "$centerSphere": [[1, 2], 0.5] } },
        });
        let mut query = as_it_is.clone();
        ids_dates_and_regexes(&mut query);
        assert_eq!(query, as_it_is);
    }

    #[test]
    fn a_pattern_beside_a_regular_expression_is_asked_as_well() {
        let regex = am_value::js::value::regex;
        let both = || bson!({ "a": { "$regex": js_regex("^jo", ""), "$all": [regex("^j.*n$", "is")] } });
        for mut find in
            [bson!({ "a": { "$like": "j%n", "$regex": "^jo" } }), bson!({ "a": { "$regex": "^jo", "$like": "j%n" } })]
        {
            ids_dates_and_regexes(&mut find);
            assert_eq!(find, both());
        }
        // Next to a list of its own, and inside a stage.
        let mut find = bson!({ "a": { "$regex": "^jo", "$like": "j%n", "$all": ["john"] } });
        ids_dates_and_regexes(&mut find);
        assert_eq!(find, bson!({ "a": { "$regex": js_regex("^jo", ""), "$all": ["john", regex("^j.*n$", "is")] } }));
        let Bson::Document(mut stage) = bson!({ "$lookup": { "from": "a", "pipeline": [{ "$match": { "a": { "$regex": "^jo", "$like": "j%n" } } }] } })
        else {
            panic!("a stage")
        };
        conditions_inside(&mut stage);
        assert_eq!(Bson::Document(stage), bson!({ "$lookup": { "from": "a", "pipeline": [{ "$match": both() }] } }));
    }

    #[test]
    fn the_conditions_inside_a_stage_are_taken_for_what_they_look_like() {
        let regex = am_value::js::value::regex;
        let text = "60ae24c8c37cd955cc144162";
        let id = ObjectId::parse_str(text).expect("an id");
        let date = bson::DateTime::from_millis(1_709_202_030_000);
        let asked = bson!({
            "ref": text, "seen": { "$gte": "2024-02-29T10:20:30.000Z", "$ne": null }, "name": { "$like": "jo%" }, "other": { "$ne": text },
            "$or": [{ "ref": { "$in": [text, "x"] } }, { "items": { "$elemMatch": { "ref": text, "n": 5 } } }, { "ref": { "$not": { "$eq": text } } }],
        });
        let taken = bson!({
            "ref": { "$in": [text, id] }, "seen": { "$gte": date, "$ne": null }, "name": { "$regex": regex("^jo", "is") }, "other": { "$nin": [text, id] },
            "$or": [
                { "ref": { "$in": [text, "x", id] } },
                { "items": { "$elemMatch": { "ref": { "$in": [text, id] }, "n": 5 } } },
                { "ref": { "$not": { "$in": [text, id] } } },
            ],
        });
        for (stage, wanted) in [
            (
                bson!({ "$lookup": { "from": "a", "pipeline": [{ "$match": asked.clone() }, { "$unionWith": { "coll": "b", "pipeline": [{ "$match": asked.clone() }] } }] } }),
                bson!({ "$lookup": { "from": "a", "pipeline": [{ "$match": taken.clone() }, { "$unionWith": { "coll": "b", "pipeline": [{ "$match": taken.clone() }] } }] } }),
            ),
            (
                bson!({ "$facet": { "one": [{ "$match": asked.clone() }] } }),
                bson!({ "$facet": { "one": [{ "$match": taken.clone() }] } }),
            ),
            (
                bson!({ "$geoNear": { "near": [1, 2], "query": asked.clone() } }),
                bson!({ "$geoNear": { "near": [1, 2], "query": taken.clone() } }),
            ),
            (
                bson!({ "$graphLookup": { "from": "a", "startWith": text, "restrictSearchWithMatch": asked.clone() } }),
                bson!({ "$graphLookup": { "from": "a", "startWith": text, "restrictSearchWithMatch": taken.clone() } }),
            ),
            (
                bson!({ "$vectorSearch": { "path": text, "filter": asked } }),
                bson!({ "$vectorSearch": { "path": text, "filter": taken } }),
            ),
            // A `$match` of the pipeline itself is converted where the pipeline is read, and nothing else is a condition.
            (bson!({ "$match": { "ref": text } }), bson!({ "$match": { "ref": text } })),
            (bson!({ "$set": { "query": { "ref": text } } }), bson!({ "$set": { "query": { "ref": text } } })),
        ] {
            let Bson::Document(mut stage) = stage else { panic!("a stage") };
            conditions_inside(&mut stage);
            assert_eq!(Bson::Document(stage), wanted);
        }
    }

    #[test]
    fn the_options_of_an_expression_are_in_one_place() {
        let regex = am_value::js::value::regex;
        let converted = |mut find: Bson| {
            ids_dates_and_regexes(&mut find);
            find
        };
        // MongoDB refuses options in both places.
        assert_eq!(
            converted(bson!({ "a": { "$regex": "%jo%", "$options": "im" } })),
            bson!({ "a": { "$regex": regex("jo", "ims") } })
        );
        assert_eq!(
            converted(bson!({ "a": { "$like": "jo%", "$options": "i" } })),
            bson!({ "a": { "$regex": regex("^jo", "is") } })
        );
        assert_eq!(
            converted(bson!({ "a": { "$regex": "/jo/m", "$options": "i" } })),
            bson!({ "a": { "$regex": regex("jo", "im") } })
        );
        // An expression without options leaves them where they stand.
        assert_eq!(
            converted(bson!({ "a": { "$regex": "^jo", "$options": "i" } })),
            bson!({ "a": { "$regex": js_regex("^jo", ""), "$options": "i" } })
        );
    }

    #[test]
    fn regular_expressions_are_written_as_texts() {
        let text = |value: &str| regex_of(&Bson::String(value.to_owned())).map(|regex| to_text(&regex));
        // `%` at an end : the pattern of `LIKE` it is for an SQL database.
        assert_eq!(text("%abc%").as_deref(), Some("/abc/is"));
        assert_eq!(text("%abc").as_deref(), Some("/abc$/is"));
        assert_eq!(text("abc%").as_deref(), Some("/^abc/is"));
        assert_eq!(text("a.c%").as_deref(), Some("/^a\\.c/is"));
        assert_eq!(text("%").as_deref(), Some("//is"));
        // Behind a backslash `%` and `_` are themselves, and a backslash before anything else is one.
        assert_eq!(text("50\\%%").as_deref(), Some("/^50%/is"));
        assert_eq!(text("%a\\_b\\c%").as_deref(), Some("/a_b\\\\c/is"));
        // Anything else is the expression itself : `%` and `_` inside it are no more than themselves.
        assert_eq!(text("a%c").as_deref(), Some("/a%c/"));
        assert_eq!(text("a_c").as_deref(), Some("/a_c/"));
        assert_eq!(text("abc").as_deref(), Some("/abc/"));
        assert_eq!(text("/^a.c$/i").as_deref(), Some("/^a.c$/i"));
        assert_eq!(text("/abc/gim").as_deref(), Some("/abc/ims"));
        assert_eq!(text("/abc").as_deref(), Some("//abc/"));
        assert_eq!(text("(unclosed"), None);
        assert_eq!(regex_of(&bson!(5)), None);

        let mut query = bson!({ "name": { "$regex": "%ab%" }, "city": { "$like": "x%" } });
        ids_dates_and_regexes(&mut query);
        // MongoDB has no `$like` : the pattern is the regular expression it stands for.
        assert_eq!(
            query.as_document().and_then(|query| query.get_document("city").ok()),
            Some(&bson::doc! { "$regex": js_regex("^x", "ig") })
        );
        assert_eq!(
            to_text(
                query
                    .as_document()
                    .expect("an object")
                    .get_document("name")
                    .expect("name")
                    .get("$regex")
                    .expect("a regex")
            ),
            "/ab/is"
        );
    }

    #[test]
    fn a_pattern_of_like_is_the_regular_expression_of_the_same_texts() {
        let text = |value: &str| like_of(&Bson::String(value.to_owned())).map(|regex| to_text(&regex));
        for (pattern, expression) in [
            // The ends, as an SQL database has them : the Node.js backend had these two the other way round.
            ("Bob%", "/^Bob/is"),
            ("%Bob", "/Bob$/is"),
            ("%Bob%", "/Bob/is"),
            // Without `%` at an end the pattern is the whole value.
            ("Bob", "/^Bob$/is"),
            // `%` and `_` wherever they stand.
            ("B%b", "/^B.*b$/is"),
            ("B_b", "/^B.b$/is"),
            ("_ob%", "/^.ob/is"),
            ("%B_b", "/B.b$/is"),
            ("%a%b%", "/a.*b/is"),
            ("a%%%b", "/^a.*b$/is"),
            ("_", "/^.$/is"),
            // Everything, however often it is said.
            ("%", "//is"),
            ("%%%", "//is"),
            // What a regular expression reads as more than itself is itself here.
            ("a.c", "/^a\\.c$/is"),
            ("%1+1=2%", "/1\\+1=2/is"),
            ("(a|b)*%", "/^\\(a\\|b\\)\\*/is"),
            ("%[x]{2}?", "/\\[x\\]\\{2\\}\\?$/is"),
            ("^a$", "/^\\^a\\$$/is"),
            ("C:\\dir%", "/^C:\\\\dir/is"),
            ("/^a/i", "/^/\\^a/i$/is"),
            ("été%", "/^été/is"),
        ] {
            assert_eq!(text(pattern).as_deref(), Some(expression), "{pattern}");
        }
        assert_eq!(like_of(&bson!("")), None);
        assert_eq!(like_of(&bson!(5)), None);
        assert_eq!(like_of(&bson!(null)), None);
    }

    /// `LIKE` as an SQL database matches it when capitals do not matter : the pattern is the whole text.
    fn like(pattern: &[char], text: &[char]) -> bool {
        match pattern.split_first() {
            None => text.is_empty(),
            // Behind a backslash they are themselves.
            Some(('\\', [letter @ ('%' | '_' | '\\'), rest @ ..])) => {
                text.first() == Some(letter) && like(rest, &text[1..])
            }
            Some(('%', rest)) => (0..=text.len()).any(|skipped| like(rest, &text[skipped..])),
            Some(('_', rest)) => !text.is_empty() && like(rest, &text[1..]),
            Some((letter, rest)) => {
                text.first().is_some_and(|first| first.to_lowercase().eq(letter.to_lowercase()))
                    && like(rest, &text[1..])
            }
        }
    }

    #[test]
    fn like_finds_in_mongodb_what_it_finds_in_an_sql_database() {
        let patterns = [
            "Bob%", "%Bob", "%Bob%", "Bob", "bob", "B_b", "B%b", "%", "%%", "_", "___", "__%", "%_", "%o%b%", "B%%b",
            "a.c", "a.c%", "%.%", "%(x)%", "(x)", "%+%", "1+1", "50%", "%50", "a|b", "%|%", "^a", "a$", "%[x]%", "{2}",
            "a*", "a?", "é%", "%É", "%\\\\%", "a\\b", "% %", "%\n%", "50\\%", "%\\%", "50\\%%", "%a\\_b%", "a\\\\b",
            "%\\",
        ];
        let texts = [
            "Bob",
            "bob",
            "BOB",
            "Bobby",
            "Jim Bob",
            "kabob",
            "B.b",
            "Bb",
            "Bxxb",
            "",
            "a.c",
            "abc",
            "a.cd",
            "(x)",
            "x",
            "1+1",
            "11",
            "50",
            "50%",
            "50 percent",
            "a|b",
            "a",
            "b",
            "^a",
            "a$",
            "[x]",
            "{2}",
            "22",
            "a*",
            "aa",
            "a?",
            "été",
            "Été chaud",
            "ÉTÉ",
            "a\\b",
            "a_b",
            "ab",
            "Jim\nBob",
            "Bob\nJim",
            "x y",
        ];
        for pattern in patterns {
            let Some(Bson::RegularExpression(expression)) = like_of(&Bson::String(pattern.to_owned())) else {
                panic!("{pattern} : a regular expression")
            };
            let compiled = regress::Regex::with_flags(expression.pattern.as_str(), expression.options.as_str())
                .unwrap_or_else(|error| panic!("{pattern} : {error}"));
            let of_pattern: Vec<char> = pattern.chars().collect();
            for text in texts {
                let of_text: Vec<char> = text.chars().collect();
                assert_eq!(
                    compiled.find(text).is_some(),
                    like(&of_pattern, &of_text),
                    "'{text}' LIKE '{pattern}', asked as /{}/{}",
                    expression.pattern,
                    expression.options
                );
            }
        }
    }

    #[test]
    fn like_is_a_pattern_of_like_wherever_it_stands_in_a_query() {
        let mut query = bson!({
            "name": { "$like": "Bob%" },
            "city": { "$not": { "$like": "%pur" } },
            "$or": [{ "tag": { "$like": "a_c" } }, { "tag": { "$regex": "Ma%" } }, { "tag": { "$regex": "^Ma" } }],
            "note": { "$like": "exactly" },
        });
        ids_dates_and_regexes(&mut query);
        assert_eq!(
            query,
            bson!({
                "name": { "$regex": regex("^Bob", "is") },
                "city": { "$not": { "$regex": regex("pur$", "is") } },
                "$or": [
                    { "tag": { "$regex": regex("^a.c$", "is") } },
                    // `$regex` reads `%` at an end as the same pattern, and is a regular expression without it.
                    { "tag": { "$regex": regex("^Ma", "is") } },
                    { "tag": { "$regex": regex("^Ma", "") } },
                ],
                "note": { "$regex": regex("^exactly$", "is") },
            })
        );
        // A regular expression of the code of an account is one already, also below `$like`.
        let of_code = regex("^jo", "i");
        let mut query = bson!({ "name": { "$like": of_code.clone() } });
        ids_dates_and_regexes(&mut query);
        assert_eq!(query, bson!({ "name": { "$regex": of_code } }));
    }
}
