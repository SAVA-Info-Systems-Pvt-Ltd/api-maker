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

use super::select::{Compared, Piece, pieces_of};
use super::{BitAnd, Builder, Dialect, RegexMatch, Remainder, Result, is_primitive, message, refused};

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
        // `%` at an end : the pattern of `LIKE` API Maker always took for `$regex` on an SQL database. With `i` it matches
        // any case, which is the word of a regular expression where there are some.
        let of_like = matches!(pattern, Bson::String(_)) && (source.starts_with('%') || source.ends_with('%'));
        if of_like && (!of_options.contains('i') || self.dialect.regex == RegexMatch::Like) {
            return self.like("$like", source);
        }
        let source = if of_like { &regex_of_like(source) } else { source };
        let expression = Expression::read(source, [of_pattern, if of_like { "is" } else { of_options }]);
        // It matches every text there is. (Not every database takes an expression of nothing.)
        if expression.source.is_empty() {
            return self.like("$like", "%");
        }
        let Expression { ref source, any_case, lines, dot_is_all } = expression;
        // The letters of MongoDB as this database writes them, in front of the pattern or next to it.
        let letters = |written: [char; 3]| -> String {
            [any_case, lines, dot_is_all]
                .into_iter()
                .zip(written)
                .filter_map(|(is, letter)| is.then_some(letter))
                .collect()
        };
        match self.dialect.regex {
            RegexMatch::Inline => {
                let pattern = in_front(&letters(['i', 'm', 's']), source);
                Ok(Compared::After(format!("REGEXP {}", self.bind(pattern))))
            }
            RegexMatch::Embedded => {
                // `m` : `^` and `$` are the ends of every line (`w`). Its `.` is the end of a line too, always.
                let mut letters = String::from(if any_case { "i" } else { "" });
                letters.push_str(if lines { "w" } else { "" });
                let pattern = in_front(&letters, &expression.for_postgres());
                Ok(Compared::After(format!("~ {}", self.bind(pattern))))
            }
            RegexMatch::Function => {
                let source = expression.for_oracle(&self.dialect)?;
                let letters = letters(['i', 'm', 'n']);
                let column = self.quote(key)?;
                let place = self.bind(Bson::String(source));
                Ok(Compared::Whole(if letters.is_empty() {
                    format!("REGEXP_LIKE({column}, {place})")
                } else {
                    format!("REGEXP_LIKE({column}, {place}, '{letters}')")
                }))
            }
            RegexMatch::Like => {
                // With `m` its ends are the ends of every line : `LIKE` has no such ends.
                let anchored = source.starts_with('^') || source.ends_with('$');
                match if lines && anchored { None } else { like_of(source, dot_is_all) } {
                    Some(pattern) => Ok(Compared::After(format!("LIKE {}", self.bind(Bson::String(pattern))))),
                    None => {
                        let with = if lines { " with the options 'm'" } else { "" };
                        message(format!(
                            "Error on building query. {} has no regular expressions : '$regex' takes what LIKE can say there (a text, '.', '.*', '[a-z]', '^' and '$' at the ends, without the option m), and '{source}'{with} says more. '$like' takes a pattern of LIKE.",
                            self.dialect.name
                        ))
                    }
                }
            }
        }
    }

    /// `$mod` : the rows whose column leaves a remainder when it is divided. The numbers count without what is behind
    /// their point, as MongoDB has it.
    fn remainder(&mut self, key: &str, operand: &Bson) -> Result<Compared> {
        let numbers: Option<Vec<Bson>> = operand.as_array().filter(|pair| pair.len() == 2).and_then(|pair| {
            pair.iter().map(|number| as_number(number).filter(|number| number.is_finite()).map(whole_number)).collect()
        });
        let Some(numbers) = numbers else {
            return message("Error on building query. '$mod' takes a divisor and a remainder : { \"$mod\": [4, 0] }.");
        };
        if as_number(&numbers[0]) == Some(0.0) {
            return refused("'$mod' does not divide by 0.");
        }
        let column = self.dialect.whole.write(&self.quote(key)?);
        let divisor = self.bind(numbers[0].clone());
        let remainder = self.bind(numbers[1].clone());
        Ok(Compared::Whole(match self.dialect.remainder {
            // (The column is a whole number here : its remainder is never `-0.00`.)
            Remainder::Function | Remainder::FunctionAndZero => format!("MOD({column}, {divisor}) = {remainder}"),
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
        let column = self.dialect.long.write(&self.quote(key)?);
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
                let one = std::slice::from_ref(operand);
                let list = operand.as_array().map_or(one, Vec::as_slice);
                let mut parts = Vec::with_capacity(list.len());
                for one in list {
                    parts.push(self.expression(one)?);
                }
                if parts.is_empty() {
                    // All of nothing are true, and none of nothing is.
                    return Ok(if operator == "$and" { "1 = 1" } else { "1 = 0" }.to_owned());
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
                if let Some(is) = is {
                    let said = |side: &Bson| plain(side).is_some_and(|value| self.is_null(value));
                    match (said(left), said(right)) {
                        (true, true) => return Ok(if operator == "$eq" { "1 = 1" } else { "1 = 0" }.to_owned()),
                        (false, true) => return Ok(format!("{} {is}", self.operand(left)?)),
                        (true, false) => return Ok(format!("{} {is}", self.operand(right)?)),
                        (false, false) => {}
                    }
                }
                let sign = match operator {
                    "$eq" => "=",
                    "$ne" => "!=",
                    "$gt" => ">",
                    "$gte" => ">=",
                    "$lt" => "<",
                    _ => "<=",
                };
                // Two numbers no column stands beside : without one the server could take them for texts.
                if number_of(left).is_some() && number_of(right).is_some() {
                    let left = self.arithmetic(" + ", &[left], "0.0")?;
                    return Ok(format!("{left} {sign} {}", self.operand(right)?));
                }
                let left = self.side(left)?;
                Ok(format!("{left} {sign} {}", self.side(right)?))
            }
            _ => not_written(expression),
        }
    }

    /// A side of a comparison. A number which a column of whole numbers beside it can not hold is told to be a number of any
    /// kind, for a server which reads it as the type of that column.
    fn side(&mut self, value: &Bson) -> Result<String> {
        let written = self.operand(value)?;
        // (The smallest whole numbers of a column have 16 bits.)
        let fits = |number: f64| number.fract() == 0.0 && number.abs() <= f64::from(i16::MAX);
        Ok(match number_of(value) {
            Some(number) if self.dialect.reads_types && !fits(number) => self.told(number, &written),
            _ => written,
        })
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
                let one = std::slice::from_ref(operand);
                let of: Vec<&Bson> = operand.as_array().map_or(one, Vec::as_slice).iter().collect();
                match (operator, of.as_slice()) {
                    ("$literal", _) if is_primitive(operand) => Ok(self.bind(operand.clone())),
                    ("$abs", [of]) => {
                        // (A number alone : without a column beside it the server could take it for a text.)
                        let of = if number_of(of).is_some() {
                            self.arithmetic(" + ", &[of], "0.0")
                        } else {
                            self.operand(of)
                        };
                        Ok(format!("ABS({})", of?))
                    }
                    ("$mod", [dividend, divisor]) => {
                        let exact = self.dialect.exact;
                        let dividend = exact.write(&self.operand(dividend)?);
                        let divisor = self.divisor(divisor, exact)?;
                        Ok(match self.dialect.remainder {
                            Remainder::Function => format!("MOD({dividend}, {divisor})"),
                            Remainder::FunctionAndZero => format!("(MOD({dividend}, {divisor}) + 0)"),
                            Remainder::Operator => format!("({dividend} % {divisor})"),
                        })
                    }
                    ("$add", [_, ..]) => self.arithmetic(" + ", &of, "0.0"),
                    ("$multiply", [_, ..]) => self.arithmetic(" * ", &of, "1.0"),
                    ("$subtract", [_, _]) => self.arithmetic(" - ", &of, "0.0"),
                    ("$divide", [dividend, divisor]) => {
                        let dividend = self.operand(dividend)?;
                        let divisor = self.divisor(divisor, super::Around::NOTHING)?;
                        Ok(if self.dialect.whole_arithmetic {
                            format!("(1.0 * {dividend} / {divisor})")
                        } else {
                            format!("({dividend} / {divisor})")
                        })
                    }
                    _ => not_written(value),
                }
            }
            other if is_primitive(other) => Ok(self.bind(other.clone())),
            _ => not_written(value),
        }
    }

    /// Some values with a sign between them. Where two whole numbers give a whole number of their size, a decimal
    /// number which changes nothing goes first (`nothing` : `0.0` before a sum, `1.0` before a product) : what is behind
    /// the point stays, and a sum which is too big for the type of its columns is one all the same.
    fn arithmetic(&mut self, sign: &str, of: &[&Bson], nothing: &str) -> Result<String> {
        let mut parts = Vec::with_capacity(of.len() + 1);
        for one in of {
            parts.push(self.operand(one)?);
        }
        if self.dialect.whole_arithmetic {
            // (`0.0 + a - b` : the sign between the values is not the one before them.)
            let before = if sign == " - " { " + " } else { sign };
            return Ok(format!("({nothing}{before}{})", parts.join(sign)));
        }
        Ok(format!("({})", parts.join(sign)))
    }

    /// What is divided by. A division by zero is an error of most databases, and one row with a zero would fail the
    /// whole request : it gives no value instead, and a comparison with none is not true.
    fn divisor(&mut self, value: &Bson, typed: super::Around) -> Result<String> {
        let written = typed.write(&self.operand(value)?);
        Ok(match number_of(value) {
            Some(number) if number != 0.0 => written,
            _ => format!("NULLIF({written}, 0)"),
        })
    }
}

/// A value of an expression which is one itself, not a column and no arithmetic.
fn plain(value: &Bson) -> Option<&Bson> {
    match value {
        Bson::String(text) if text.starts_with('$') => None,
        Bson::Document(_) => only_operator(value).filter(|(operator, _)| *operator == "$literal").map(|(_, of)| of),
        other => Some(other),
    }
}

/// The number a value of an expression is, when it is one itself.
fn number_of(value: &Bson) -> Option<f64> {
    plain(value).and_then(as_number)
}

/// A number without what is behind its point.
fn whole_number(number: f64) -> Bson {
    let number = number.trunc();
    #[expect(clippy::cast_possible_truncation, reason = "checked to be in the range")]
    if number.abs() <= f64::from(i32::MAX) {
        Bson::Int32(number as i32)
    } else if number.abs() <= 9_007_199_254_740_991.0 {
        Bson::Int64(number as i64)
    } else {
        Bson::Double(number)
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

/// A regular expression of a filter with its options, read as MongoDB reads it.
struct Expression {
    source: String,
    /// `i` : any case.
    any_case: bool,
    /// `m` : `^` and `$` are the ends of every line.
    lines: bool,
    /// `s` : `.` is the end of a line too.
    dot_is_all: bool,
}

/// A part of a regular expression.
enum Part<'a> {
    /// A character with a backslash before it.
    Escaped(char),
    /// One of some characters, as it is written : `[a-z]`.
    Class(&'a str),
    /// Any other character.
    Letter(char),
}

/// The parts of a regular expression, one after the other.
fn parts(source: &str) -> impl Iterator<Item = Part<'_>> {
    let mut rest = source;
    std::iter::from_fn(move || {
        let mut letters = rest.chars();
        let letter = letters.next()?;
        let part = match letter {
            '\\' => letters.next().map_or(Part::Letter(letter), Part::Escaped),
            '[' => match class_end(rest) {
                Some(end) => {
                    let class = &rest[..end];
                    rest = &rest[end..];
                    return Some(Part::Class(class));
                }
                None => Part::Letter(letter),
            },
            other => Part::Letter(other),
        };
        rest = letters.as_str();
        Some(part)
    })
}

/// Where the list of characters a text starts with ends, after its `]`. A `]` which comes first is one of them, and so is
/// what stands behind a backslash, or in the name of a class (`[[:alpha:]]`).
fn class_end(source: &str) -> Option<usize> {
    let mut letters = source.char_indices().skip(1).peekable();
    letters.next_if(|(_, letter)| *letter == '^');
    letters.next_if(|(_, letter)| *letter == ']');
    while let Some((at, letter)) = letters.next() {
        match letter {
            ']' => return Some(at + 1),
            '\\' => drop(letters.next()),
            '[' if source[at..].starts_with("[:") => {
                let named = source[at..].find(":]")? + at + 1;
                while letters.next_if(|(next, _)| *next <= named).is_some() {}
            }
            _ => {}
        }
    }
    None
}

impl Expression {
    /// `options` : the letters beside the expression. The ones in front of it (`(?i)^ma`) count too, and `x` is done here : the
    /// blanks and the notes of the expression are taken out of it.
    fn read(source: &str, options: [&str; 2]) -> Self {
        let mut letters: String = options.concat();
        let mut source = source;
        while let Some((written, rest)) = source.strip_prefix("(?").and_then(|rest| rest.split_once(')'))
            && !written.is_empty()
            && written.chars().all(|letter| matches!(letter, 'i' | 'm' | 's' | 'x'))
        {
            letters.push_str(written);
            source = rest;
        }
        let source = if letters.contains('x') { without_blanks(source) } else { source.to_owned() };
        let has = |letter: char| letters.contains(letter);
        Self { source, any_case: has('i'), lines: has('m'), dot_is_all: has('s') }
    }

    /// The expression as PostgreSQL reads it the same way : `.` is no end of a line unless `s` says it is, and the ends of a
    /// word are `\y` there (`\b` is another character).
    fn for_postgres(&self) -> String {
        let mut out = String::with_capacity(self.source.len());
        for part in parts(&self.source) {
            match part {
                Part::Letter('.') if !self.dot_is_all => out.push_str("[^\\n]"),
                Part::Letter(letter) => out.push(letter),
                Part::Class(class) => out.push_str(class),
                Part::Escaped(letter) => {
                    out.push('\\');
                    out.push(match letter {
                        'b' => 'y',
                        'B' => 'Y',
                        'z' => 'Z',
                        other => other,
                    });
                }
            }
        }
        out
    }

    /// The expression as Oracle reads it the same way : a group is written `(`, whether it is remembered or not.
    ///
    /// # Errors
    ///
    /// For what Oracle would read as something else, or not at all : the ends of a word, and conditions on what stands around.
    fn for_oracle(&self, dialect: &Dialect) -> Result<String> {
        let mut out = String::with_capacity(self.source.len());
        let mut parts = parts(&self.source).peekable();
        while let Some(part) = parts.next() {
            match part {
                Part::Letter('(') if matches!(parts.peek(), Some(Part::Letter('?'))) => {
                    parts.next();
                    if !matches!(parts.next(), Some(Part::Letter(':'))) {
                        return self.says_more(dialect, "(?");
                    }
                    out.push('(');
                }
                Part::Escaped(letter @ ('b' | 'B')) => return self.says_more(dialect, &format!("\\{letter}")),
                Part::Letter(letter) => out.push(letter),
                Part::Class(class) => out.push_str(class),
                Part::Escaped(letter) => {
                    out.push('\\');
                    out.push(letter);
                }
            }
        }
        Ok(out)
    }

    fn says_more<T>(&self, dialect: &Dialect, what: &str) -> Result<T> {
        refused(&format!("The regular expressions of {} have no '{what}' : '{}'.", dialect.name, self.source))
    }
}

/// A regular expression without its blanks and its notes (`#` to the end of a line), which say nothing with the option `x`. The
/// ones in a list of characters, or behind a backslash, are characters.
fn without_blanks(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut in_note = false;
    for part in parts(source) {
        match part {
            Part::Letter('\n') if in_note => in_note = false,
            _ if in_note => {}
            Part::Letter('#') => in_note = true,
            Part::Letter(letter) if letter.is_whitespace() => {}
            Part::Letter(letter) => out.push(letter),
            Part::Class(class) => out.push_str(class),
            // A blank behind a backslash is one : without the backslash it is one for every database.
            Part::Escaped(letter) if letter.is_whitespace() => out.push(letter),
            Part::Escaped(letter) => {
                out.push('\\');
                out.push(letter);
            }
        }
    }
    out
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
///
/// `.` is no end of a line, unless the option `s` says so (`dot_is_all`). Of `.*` a `LIKE` can not say that : it goes over
/// the ends of lines.
fn like_of(source: &str, dot_is_all: bool) -> Option<String> {
    let one = if dot_is_all { "_" } else { "[^\n]" };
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
                    like.push_str(if letters.next() == Some('+') { one } else { "" });
                    like.push('%');
                    // As few as can be, or as many : the same texts match.
                    if letters.peek() == Some(&'?') {
                        letters.next();
                    }
                    continue;
                }
                _ => like.push_str(one),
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

/// A pattern of `LIKE` as the regular expression which matches the same texts, with the option `s` : `%` is any text, `_` any
/// one character, and behind a backslash they are themselves.
#[must_use]
pub fn regex_of_like(pattern: &str) -> String {
    let pieces = pieces_of(pattern);
    // `%` at an end leaves that end open : an expression matches anywhere unless it says where.
    let from = pieces.iter().take_while(|piece| **piece == Piece::Any).count();
    let to = pieces.len() - pieces[from..].iter().rev().take_while(|piece| **piece == Piece::Any).count();
    let mut source = String::with_capacity(pattern.len() + 8);
    if from == 0 {
        source.push('^');
    }
    let mut after_any = false;
    for piece in &pieces[from..to] {
        // Several `%` in a row say what one says.
        if std::mem::replace(&mut after_any, *piece == Piece::Any) && after_any {
            continue;
        }
        match piece {
            Piece::Any => source.push_str(".*"),
            Piece::One => source.push('.'),
            Piece::Letter(letter) => {
                if "\\^$.|?*+()[]{}".contains(*letter) {
                    source.push('\\');
                }
                source.push(*letter);
            }
        }
    }
    if to == pieces.len() && from < to {
        source.push('$');
    }
    source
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
            ("^a.c", Some("a[^\n]c%")),
            ("^a.*z$", Some("a%z")),
            ("^a.+z$", Some("a[^\n]%z")),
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
            assert_eq!(like_of(regex, false).as_deref(), like, "{regex}");
            // With the option `s` a `.` is the end of a line too.
            let like = like.map(|like| like.replace("[^\n]", "_"));
            assert_eq!(like_of(regex, true), like, "{regex}, s");
        }
    }

    #[test]
    fn a_pattern_of_like_is_a_regular_expression() {
        for (like, regex) in [
            ("Bob%", "^Bob"),
            ("%son", "son$"),
            ("%ar%", "ar"),
            ("%", ""),
            ("%%", ""),
            ("a%b_%", "^a.*b."),
            ("a%%%b%%c", "^a.*b.*c$"),
            ("%1+1.%", "1\\+1\\."),
            ("%50\\%", "50%$"),
            ("50\\%%", "^50%"),
            ("%a\\\\b\\c_", "a\\\\b\\\\c.$"),
        ] {
            assert_eq!(regex_of_like(like), regex, "{like}");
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
