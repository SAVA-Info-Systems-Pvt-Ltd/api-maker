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
use bson::Bson;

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
            if like
                && !object.contains_key("$regex")
                && let Some(pattern) = object.remove("$like")
            {
                object.insert("$regex", pattern);
            }
        }
        _ => {}
    }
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
/// character, and every other character is itself. The pattern says what the whole value is, as it does for an
/// SQL database : `Bob%` starts with it, `%Bob` ends with it, `%Bob%` holds it, and `Bob` is it. Capitals do not
/// matter, as most collations of an SQL database have it. `None` when it is no text, or an empty one.
///
/// The Node.js backend had the two ends the other way round (`Bob%` ended with `Bob`), and took what stands
/// between them for a regular expression.
#[must_use]
pub fn like_of(value: &Bson) -> Option<Bson> {
    let Bson::String(pattern) = value else { return None };
    if pattern.is_empty() {
        return None;
    }
    // `%` at an end leaves that end open : a regular expression matches anywhere unless it says where.
    let inner = pattern.trim_matches('%');
    let mut source = String::with_capacity(inner.len() + 2);
    if !pattern.starts_with('%') {
        source.push('^');
    }
    let mut letters = inner.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '%' => {
                // Several in a row say what one says.
                while letters.next_if_eq(&'%').is_some() {}
                source.push_str(".*");
            }
            '_' => source.push('.'),
            // What a regular expression reads as more than itself.
            '\\' | '^' | '$' | '.' | '|' | '?' | '*' | '+' | '(' | ')' | '[' | ']' | '{' | '}' => {
                source.push('\\');
                source.push(letter);
            }
            other => source.push(other),
        }
    }
    if !pattern.ends_with('%') {
        source.push('$');
    }
    // `i` : capitals do not matter. `s` : `%` and `_` match the end of a line too.
    Some(regex(&source, "is"))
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
        // A regular expression of the code of an account : it is one, with the options it has.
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
                "name": { "$regex": regex.clone(), "$options": "m" },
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
    fn regular_expressions_are_written_as_texts() {
        let text = |value: &str| regex_of(&Bson::String(value.to_owned())).map(|regex| to_text(&regex));
        // `%` at an end : the pattern of `LIKE` it is for an SQL database.
        assert_eq!(text("%abc%").as_deref(), Some("/abc/is"));
        assert_eq!(text("%abc").as_deref(), Some("/abc$/is"));
        assert_eq!(text("abc%").as_deref(), Some("/^abc/is"));
        assert_eq!(text("a.c%").as_deref(), Some("/^a\\.c/is"));
        assert_eq!(text("%").as_deref(), Some("//is"));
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
            "a*", "a?", "é%", "%É", "%\\%", "a\\b", "% %", "%\n%",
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
