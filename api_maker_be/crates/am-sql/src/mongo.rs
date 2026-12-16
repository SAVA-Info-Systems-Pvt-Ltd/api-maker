//! What a filter of MongoDB says and json-sql-builder2 has no operator for.
//!
//! A `find` is written for every kind of database as MongoDB writes a filter. json-sql-builder2 knows the
//! operators the two have in common (`$eq`, `$in`, `$and`, ...). The others an SQL database can answer are
//! written here : `$nor`, `$exists`, `$regex` with its `$options`, `$mod`, the operators of bits, `$expr` as far
//! as it compares columns and values, and `$comment` next to the conditions, which says nothing about the rows.
//!
//! What no SQL database answers stays an unknown operator, as the builder of Node.js has it : what is asked of
//! the items of a list (`$elemMatch`, `$all`, `$size`), of the kind of a value (`$type`), of places
//! (`$geoWithin`, `$near`, ...), and the conditions MongoDB runs itself (`$text`, `$where`, `$jsonSchema`).
//!
//! `NULL` is what SQL has for a column without a value, and a comparison with it is neither true nor false : a
//! row whose column is `NULL` is matched by none of `$ne`, `$nin`, `$not` and `$nor`, where MongoDB matches a
//! document without the field. A filter says `{ column: null }` to ask for those rows.

use am_value::js::value::{as_number, is_truthy};
use bson::{Bson, Document};

use super::select::Compared;
use super::{BitAnd, Builder, RegexMatch, Remainder, Result, is_primitive, message};

/// Whether a key of a filter is a condition of MongoDB on the row as a whole which json-sql-builder2 does not
/// know.
pub(super) fn is_condition(key: &str) -> bool {
    matches!(key, "$nor" | "$expr" | "$comment") || is_of_mongodb_alone(key)
}

/// The conditions on the row as a whole which MongoDB runs itself : no SQL database is asked them.
pub(super) fn is_of_mongodb_alone(key: &str) -> bool {
    matches!(key, "$text" | "$where" | "$jsonSchema")
}

/// The message for an operator no SQL database is asked : the one json-sql-builder2 has for an operator of a
/// column it does not know.
pub(super) fn unknown<T>(operator: &str) -> Result<T> {
    message(format!("Error on building query. Unknown Operator '{operator}' found."))
}

/// The pattern of a `$regex` and its `$options`, when the two operators of an object are those.
pub(super) fn regex_and_options(operators: &Document) -> Option<(&Bson, &Bson)> {
    if operators.len() != 2 {
        return None;
    }
    Some((operators.get("$regex")?, operators.get("$options")?))
}

impl Builder {
    /// A condition on a column with an operator json-sql-builder2 does not know. `None` for an operator which
    /// is none an SQL database answers.
    pub(super) fn of_mongodb(&mut self, key: &str, operator: &str, operand: &Bson) -> Result<Option<Compared>> {
        Ok(Some(match operator {
            // A column of a table is always there : what it can lack is a value.
            "$exists" => Compared::After(if is_truthy(operand) { "IS NOT NULL" } else { "IS NULL" }.to_owned()),
            "$regex" => self.regex(key, operand, None)?,
            "$mod" => self.remainder(key, operand)?,
            "$bitsAllSet" | "$bitsAnySet" | "$bitsAllClear" | "$bitsAnyClear" => self.bits(key, operator, operand)?,
            _ => return Ok(None),
        }))
    }

    /// A column matched against a regular expression : `$regex` with its `$options`, or a regular expression in
    /// the place of a value.
    ///
    /// Without an option the database decides whether capitals matter, as it does for `=` and `LIKE` : a
    /// collation of MySQL and MariaDB usually says they do not. `i` says they do not, everywhere.
    pub(super) fn regex(&mut self, key: &str, pattern: &Bson, options: Option<&Bson>) -> Result<Compared> {
        let (source, of_pattern): (&str, &str) = match pattern {
            Bson::String(source) => (source.as_str(), ""),
            Bson::RegularExpression(regex) => (regex.pattern.as_str(), regex.options.as_str()),
            _ => return message("Error on building query. '$regex' takes a text or a regular expression."),
        };
        let of_options = match options {
            None | Some(Bson::Null | Bson::Undefined) => "",
            Some(Bson::String(options)) => options.as_str(),
            Some(_) => return message("Error on building query. '$options' takes a text : the letters i, m, s and x."),
        };
        // `%` at an end : the pattern of `LIKE` API Maker always took for `$regex` on an SQL database.
        if matches!(pattern, Bson::String(_))
            && of_options.is_empty()
            && (source.starts_with('%') || source.ends_with('%'))
        {
            return Ok(Compared::After(format!("LIKE {}", self.add_value(pattern)?)));
        }
        let has = |letter: char| of_pattern.contains(letter) || of_options.contains(letter);
        // The letters of MongoDB as this database writes them, in front of the pattern or next to it.
        let mut letters = String::new();
        match self.dialect.regex {
            RegexMatch::Inline => {
                for letter in ['i', 'm', 's', 'x'] {
                    if has(letter) {
                        letters.push(letter);
                    }
                }
                Ok(Compared::After(format!("REGEXP {}", self.bind(in_front(&letters, source)))))
            }
            RegexMatch::Embedded => {
                if has('i') {
                    letters.push('i');
                }
                // `m` : `^` and `$` are the ends of every line. `s` : `.` is the end of a line too.
                match (has('m'), has('s')) {
                    (true, true) => letters.push('w'),
                    (true, false) => letters.push('n'),
                    (false, true) => letters.push('s'),
                    (false, false) => {}
                }
                if has('x') {
                    letters.push('x');
                }
                Ok(Compared::After(format!("~ {}", self.bind(in_front(&letters, source)))))
            }
            RegexMatch::Function => {
                for (letter, written) in [('i', 'i'), ('m', 'm'), ('s', 'n'), ('x', 'x')] {
                    if has(letter) {
                        letters.push(written);
                    }
                }
                let column = self.quote(key)?;
                let place = self.bind(Bson::String(source.to_owned()));
                Ok(Compared::Whole(if letters.is_empty() {
                    format!("REGEXP_LIKE({column}, {place})")
                } else {
                    format!("REGEXP_LIKE({column}, {place}, '{letters}')")
                }))
            }
            RegexMatch::Like => {
                // With `x` the blanks of the expression say nothing, and with `m` its ends are the ends of
                // every line : `LIKE` has neither.
                let anchored = source.starts_with('^') || source.ends_with('$');
                let pattern = if has('x') || (has('m') && anchored) { None } else { like_of(source) };
                match pattern {
                    Some(pattern) => Ok(Compared::After(format!("LIKE {}", self.bind(Bson::String(pattern))))),
                    None => {
                        let options: String = ['m', 'x'].into_iter().filter(|letter| has(*letter)).collect();
                        let with =
                            if options.is_empty() { String::new() } else { format!(" with the options '{options}'") };
                        message(format!(
                            "Error on building query. {} has no regular expressions : '$regex' takes what LIKE can say there (a text, '.', '.*', '[a-z]', '^' and '$' at the ends, without the options m and x), and '{source}'{with} says more. '$like' takes a pattern of LIKE.",
                            self.dialect.name
                        ))
                    }
                }
            }
        }
    }

    /// `$mod` : the rows whose column leaves a remainder when it is divided.
    fn remainder(&mut self, key: &str, operand: &Bson) -> Result<Compared> {
        let numbers = match operand {
            Bson::Array(pair) if pair.len() == 2 && pair.iter().all(|number| as_number(number).is_some()) => pair,
            _ => {
                return message(
                    "Error on building query. '$mod' takes a divisor and a remainder : { \"$mod\": [4, 0] }.",
                );
            }
        };
        let column = self.quote(key)?;
        let divisor = self.bind(numbers[0].clone());
        let remainder = self.bind(numbers[1].clone());
        Ok(Compared::Whole(match self.dialect.remainder {
            Remainder::Function => format!("MOD({column}, {divisor}) = {remainder}"),
            Remainder::Operator => format!("{column} % {divisor} = {remainder}"),
        }))
    }

    /// `$bitsAllSet`, `$bitsAnySet`, `$bitsAllClear` and `$bitsAnyClear` : what the bits of a column are.
    fn bits(&mut self, key: &str, operator: &str, operand: &Bson) -> Result<Compared> {
        let Some(mask) = mask_of(operand) else {
            return message(format!(
                "Error on building query. '{operator}' takes the bits as a number, or the list of their positions : {{ \"{operator}\": [1, 5] }}."
            ));
        };
        let column = self.quote(key)?;
        let place = self.bind(mask.clone());
        let shared = match self.dialect.bit_and {
            BitAnd::Operator => format!("({column} & {place})"),
            BitAnd::Function => format!("BITAND({column}, {place})"),
        };
        Ok(Compared::Whole(match operator {
            "$bitsAllSet" => format!("{shared} = {}", self.bind(mask)),
            "$bitsAnySet" => format!("{shared} <> 0"),
            "$bitsAllClear" => format!("{shared} = 0"),
            _ => format!("{shared} <> {}", self.bind(mask)),
        }))
    }

    /// The condition of `$expr` : comparisons of columns (`"$price"`) and values, with `$and`, `$or` and `$not`.
    pub(super) fn expression(&mut self, expression: &Bson) -> Result<String> {
        let Some((operator, operand)) = only_operator(expression) else { return not_written(expression) };
        match operator {
            "$and" | "$or" => {
                let Bson::Array(list) = operand else { return not_written(expression) };
                let mut parts = Vec::with_capacity(list.len());
                for one in list {
                    parts.push(self.expression(one)?);
                }
                if parts.is_empty() {
                    return not_written(expression);
                }
                Ok(format!("({})", parts.join(if operator == "$and" { " AND " } else { " OR " })))
            }
            "$not" => {
                let negated = match operand {
                    Bson::Array(list) if list.len() == 1 => &list[0],
                    other => other,
                };
                Ok(format!("NOT ({})", self.expression(negated)?))
            }
            "$eq" | "$ne" | "$gt" | "$gte" | "$lt" | "$lte" => {
                let Bson::Array(sides) = operand else { return not_written(expression) };
                let [left, right] = sides.as_slice() else { return not_written(expression) };
                // `NULL` is equal to nothing : it is asked for in the words SQL has for it.
                let is = match operator {
                    "$eq" => Some("IS NULL"),
                    "$ne" => Some("IS NOT NULL"),
                    _ => None,
                };
                match (is, left, right) {
                    (Some(is), value, Bson::Null) | (Some(is), Bson::Null, value) => {
                        Ok(format!("{} {is}", self.operand(value)?))
                    }
                    _ => {
                        let sign = match operator {
                            "$eq" => "=",
                            "$ne" => "!=",
                            "$gt" => ">",
                            "$gte" => ">=",
                            "$lt" => "<",
                            _ => "<=",
                        };
                        let left = self.operand(left)?;
                        Ok(format!("{left} {sign} {}", self.operand(right)?))
                    }
                }
            }
            _ => not_written(expression),
        }
    }

    /// A value of an expression : a column (`"$price"`), a value, or the arithmetic of some.
    fn operand(&mut self, value: &Bson) -> Result<String> {
        match value {
            Bson::String(text) => match text.strip_prefix('$') {
                // `$$NOW` and its kind are variables of MongoDB.
                Some(column) if !column.is_empty() && !column.starts_with('$') => self.quote(column),
                Some(_) => not_written(value),
                None => Ok(self.bind(value.clone())),
            },
            Bson::Document(_) => {
                let Some((operator, operand)) = only_operator(value) else { return not_written(value) };
                // One value can come without the list around it : `{ $abs: "$balance" }`.
                let of: &[Bson] = match operand {
                    Bson::Array(list) => list,
                    one => std::slice::from_ref(one),
                };
                let sign = match (operator, of.len()) {
                    ("$literal", _) if is_primitive(operand) => return Ok(self.bind(operand.clone())),
                    ("$abs", 1) => return Ok(format!("ABS({})", self.operand(&of[0])?)),
                    ("$mod", 2) => {
                        let dividend = self.operand(&of[0])?;
                        let divisor = self.operand(&of[1])?;
                        return Ok(match self.dialect.remainder {
                            Remainder::Function => format!("MOD({dividend}, {divisor})"),
                            Remainder::Operator => format!("({dividend} % {divisor})"),
                        });
                    }
                    ("$add", 1..) => " + ",
                    ("$multiply", 1..) => " * ",
                    ("$subtract", 2) => " - ",
                    ("$divide", 2) => " / ",
                    _ => return not_written(value),
                };
                let mut parts = Vec::with_capacity(of.len());
                for one in of {
                    parts.push(self.operand(one)?);
                }
                Ok(format!("({})", parts.join(sign)))
            }
            other if is_primitive(other) => Ok(self.bind(other.clone())),
            _ => not_written(value),
        }
    }
}

/// The operator and the operand of an object which is one operator : `{ $gt: [...] }`.
fn only_operator(expression: &Bson) -> Option<(&str, &Bson)> {
    let Bson::Document(object) = expression else { return None };
    let mut operators = object.iter();
    match (operators.next(), operators.next()) {
        (Some((operator, operand)), None) => Some((operator.as_str(), operand)),
        _ => None,
    }
}

/// The message for a part of `$expr` an SQL database is not asked.
fn not_written<T>(expression: &Bson) -> Result<T> {
    message(format!(
        "Error on building query. '$expr' is written for an SQL database with comparisons ($eq, $ne, $gt, $gte, $lt, $lte), $and, $or, $not and arithmetic ($add, $subtract, $multiply, $divide, $mod, $abs) of columns (\"$price\") and values : {} is none of them.",
        am_value::json::to_string(expression)
    ))
}

/// A pattern with the letters of its options in front : `(?i)^jo`.
fn in_front(letters: &str, source: &str) -> Bson {
    Bson::String(if letters.is_empty() { source.to_owned() } else { format!("(?{letters}){source}") })
}

/// The bits an operator of bits names : a number whose bits they are, or the list of their positions (the
/// first one is 0).
fn mask_of(operand: &Bson) -> Option<Bson> {
    match operand {
        Bson::Array(positions) => {
            let mut mask = 0_i64;
            for position in positions {
                let position = as_number(position).filter(|at| at.fract() == 0.0 && (0.0..63.0).contains(at))?;
                #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "between 0 and 62")]
                let position = position as u32;
                mask |= 1_i64 << position;
            }
            Some(i32::try_from(mask).map_or(Bson::Int64(mask), Bson::Int32))
        }
        number => {
            as_number(number).filter(|bits| bits.fract() == 0.0 && (0.0..=9_007_199_254_740_991.0).contains(bits))?;
            Some(number.clone())
        }
    }
}

/// A regular expression as the pattern of `LIKE` which matches the same texts, when `LIKE` can say it : a text,
/// `.` (any character), `.*` and `.+` (any text), `\d` and `[a-z]` (one character of some), with `^` and `$` at
/// its ends. The pattern is written for a `LIKE` which takes `[a-z]` itself.
fn like_of(source: &str) -> Option<String> {
    let mut like = String::with_capacity(source.len() + 2);
    let anchored = source.starts_with('^');
    if !anchored {
        like.push('%');
    }
    let mut letters = source[usize::from(anchored)..].chars().peekable();
    let mut ended = false;
    while let Some(letter) = letters.next() {
        // Nothing follows the end of the text.
        if ended {
            return None;
        }
        match letter {
            '$' => {
                ended = true;
                continue;
            }
            '.' => match letters.peek() {
                Some('*' | '+') => {
                    like.push_str(if letters.next() == Some('+') { "_%" } else { "%" });
                    // As few as can be, or as many : the same texts match.
                    if letters.peek() == Some(&'?') {
                        letters.next();
                    }
                    continue;
                }
                _ => like.push('_'),
            },
            '\\' => match letters.next()? {
                'd' => like.push_str("[0-9]"),
                // `\w`, `\s`, `\b`, `\1` : more than one character of a list.
                escaped if escaped.is_ascii_alphanumeric() => return None,
                escaped => push_literal(&mut like, escaped),
            },
            '[' => {
                like.push('[');
                let mut first = true;
                loop {
                    match letters.next()? {
                        ']' if !first => break,
                        ']' | '\\' | '[' => return None,
                        inner => like.push(inner),
                    }
                    first = false;
                }
                like.push(']');
            }
            '*' | '+' | '?' | '{' | '}' | '(' | ')' | '|' | '^' => return None,
            other => push_literal(&mut like, other),
        }
        // What was written is one character : how often it comes is more than `LIKE` says.
        if matches!(letters.peek(), Some('*' | '+' | '?' | '{')) {
            return None;
        }
    }
    if !ended {
        like.push('%');
    }
    Some(like)
}

/// A character of a text in a pattern of `LIKE` : the ones `LIKE` reads as more than themselves stand in
/// brackets.
fn push_literal(like: &mut String, letter: char) {
    if matches!(letter, '%' | '_' | '[') {
        like.push('[');
        like.push(letter);
        like.push(']');
    } else {
        like.push(letter);
    }
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    #[test]
    fn a_regular_expression_is_a_pattern_of_like_when_like_can_say_it() {
        for (regex, like) in [
            ("abc", Some("%abc%")),
            ("^abc", Some("abc%")),
            ("abc$", Some("%abc")),
            ("^abc$", Some("abc")),
            ("^a.c", Some("a_c%")),
            ("^a.*z$", Some("a%z")),
            ("^a.+z$", Some("a_%z")),
            ("^a.*?z$", Some("a%z")),
            ("^[A-C]\\d", Some("[A-C][0-9]%")),
            ("^[^x]y", Some("[^x]y%")),
            ("100%", Some("%100[%]%")),
            ("a_b", Some("%a[_]b%")),
            ("a\\.b", Some("%a.b%")),
            ("a\\[b", Some("%a[[]b%")),
            ("^$", Some("")),
            ("", Some("%%")),
            ("a+", None),
            ("a*", None),
            ("ab?", None),
            ("a|b", None),
            ("(ab)", None),
            ("a{2}", None),
            ("a$b", None),
            ("a^b", None),
            ("\\w", None),
            ("[a-z]+", None),
            ("[]a]", None),
            ("[ab", None),
            ("a\\", None),
        ] {
            assert_eq!(like_of(regex).as_deref(), like, "{regex}");
        }
    }

    #[test]
    fn bits_are_a_number_or_the_list_of_their_positions() {
        assert_eq!(mask_of(&bson!(35)), Some(bson!(35)));
        assert_eq!(mask_of(&bson!([0, 1, 5])), Some(bson!(35)));
        assert_eq!(mask_of(&bson!([])), Some(bson!(0)));
        assert_eq!(mask_of(&bson!([40])), Some(Bson::Int64(1 << 40)));
        assert_eq!(mask_of(&bson!([63])), None);
        assert_eq!(mask_of(&bson!([1.5])), None);
        assert_eq!(mask_of(&bson!(-1)), None);
        assert_eq!(mask_of(&bson!("35")), None);
    }
}
