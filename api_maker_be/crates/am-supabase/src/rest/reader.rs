//! The reading of a text by the rules of PostgREST's parser library (Haskell's Parsec), with the same words for what can
//! not be read.
//!
//! PostgREST answers a request it can not read with the place its parser stopped at and what it expected there
//! (`unexpected "1" expecting operator (eq, gt, ...)`, column 3). Which things are named follows from how Parsec tries one
//! part after the other, so this goes the same way :
//!
//! - a part which fails has *taken* something of the text, or nothing : [`Reader::or`] tries its second part only when the
//!   first one took nothing ;
//! - [`Reader::attempt`] gives back what a part took when it fails, and keeps the place where it failed ;
//! - of two errors the one further into the text is said, two of one place are said together ;
//! - [`Reader::named`] says one name for a part which could not even start, instead of all the characters it may start with.
//!
//! A text is read without any of it first : only one which can not be read is read again, to say why.

use std::mem::take;

use super::error::ApiError;

/// A part could not be read. Whether it took something shows in the place of the reader, why is in its [`Fault`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stopped;

/// What a part reads.
pub(super) type Read<T> = Result<T, Stopped>;

/// One thing an error says.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Said {
    /// What stands there and fits nothing : a character, or the end of the text.
    Found(Option<char>),
    /// What stands there although it must not.
    Refused(char),
    /// What would fit.
    Wanted(String),
}

/// Why a part could not be read, or what more it could have read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Fault {
    /// The place (in bytes).
    at: usize,
    said: Vec<Said>,
}

impl Fault {
    /// Two as one : the one further into the text, both when they are of one place. One which says nothing counts for nothing.
    fn and(mut self, mut other: Self) -> Self {
        match (self.said.is_empty(), other.said.is_empty()) {
            (false, true) => self,
            (true, false) => other,
            _ => match self.at.cmp(&other.at) {
                std::cmp::Ordering::Equal => {
                    self.said.append(&mut other.said);
                    self
                }
                std::cmp::Ordering::Greater => self,
                std::cmp::Ordering::Less => other,
            },
        }
    }
}

/// A character as Haskell writes it inside quotes : `é` is `\233`, a line feed `\n`. `quote` : the quotes around it.
fn written(found: char, quote: char) -> String {
    const NAMES: [&str; 32] = [
        "NUL", "SOH", "STX", "ETX", "EOT", "ENQ", "ACK", "a", "b", "t", "n", "v", "f", "r", "SO", "SI", "DLE", "DC1",
        "DC2", "DC3", "DC4", "NAK", "SYN", "ETB", "CAN", "EM", "SUB", "ESC", "FS", "GS", "RS", "US",
    ];
    let code = u32::from(found);
    match found {
        '\\' => "\\\\".to_owned(),
        _ if found == quote => format!("\\{found}"),
        '\u{7f}' => "\\DEL".to_owned(),
        _ if code > 0x7f => format!("\\{code}"),
        _ => NAMES.get(code as usize).map_or_else(|| found.to_string(), |name| format!("\\{name}")),
    }
}

/// `a`, `a or b`, `a, b or c` : each once.
fn listed(said: impl Iterator<Item = String>) -> String {
    let mut words: Vec<String> = Vec::new();
    for word in said {
        if !word.is_empty() && !words.contains(&word) {
            words.push(word);
        }
    }
    let Some(last) = words.pop() else { return String::new() };
    if words.is_empty() { last } else { format!("{} or {last}", words.join(", ")) }
}

/// Reads a text with a part of the grammar. `what` names it for the error (`filter`), `shown` is the text the error shows.
///
/// # Errors
///
/// `PGRST100`, as PostgREST says it.
pub(super) fn read<'t, T>(
    what: &str,
    text: &'t str,
    shown: &str,
    part: impl Fn(&mut Reader<'t>) -> Read<T>,
) -> Result<T, ApiError> {
    if let Ok(found) = part(&mut Reader::new(text, false)) {
        return Ok(found);
    }
    let mut reader = Reader::new(text, true);
    part(&mut reader).map_err(|Stopped| {
        let (line, column) = reader.place();
        ApiError::parse(what, shown, (line, column), reader.why())
    })
}

/// A reader of a text.
pub(super) struct Reader<'a> {
    text: &'a str,
    /// How much of it is taken (in bytes).
    at: usize,
    /// Why the part which stopped did, or what the part before this place could have taken more.
    fault: Fault,
    /// Whether that is noted.
    notes: bool,
}

impl<'a> Reader<'a> {
    const fn new(text: &'a str, notes: bool) -> Self {
        Self { text, at: 0, fault: Fault { at: 0, said: Vec::new() }, notes }
    }

    /// The line and the column of the fault, as Parsec counts them : a tab goes to the next column after a multiple of 8.
    fn place(&self) -> (usize, usize) {
        let before = self.text.get(..self.fault.at).unwrap_or(self.text);
        before.chars().fold((1, 1), |(line, column), found| match found {
            '\n' => (line + 1, 1),
            '\t' => (line, column + 8 - (column - 1) % 8),
            _ => (line, column + 1),
        })
    }

    /// What the fault says.
    fn why(&self) -> String {
        let said = &self.fault.said;
        let refused = listed(said.iter().filter_map(|one| match one {
            Said::Refused(found) => Some(format!("'{}'", written(*found, '\''))),
            _ => None,
        }));
        let found = said.iter().find_map(|one| match one {
            Said::Found(found) => Some(*found),
            _ => None,
        });
        let wanted = listed(said.iter().filter_map(|one| match one {
            Said::Wanted(what) => Some(what.clone()),
            _ => None,
        }));
        let unexpected = match (refused.is_empty(), found) {
            (false, _) => format!("unexpected {refused}"),
            (true, Some(Some(found))) => format!("unexpected \"{}\"", written(found, '"')),
            (true, Some(None)) => "unexpected end of input".to_owned(),
            (true, None) => String::new(),
        };
        let expecting = if wanted.is_empty() { String::new() } else { format!("expecting {wanted}") };
        match (unexpected.is_empty(), expecting.is_empty()) {
            (true, true) => "unknown parse error".to_owned(),
            (false, true) => unexpected,
            (true, false) => expecting,
            (false, false) => format!("{unexpected} {expecting}"),
        }
    }

    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn next(&self) -> Option<char> {
        self.rest().chars().next()
    }

    /// Notes a fault of the place `at`, with the ones noted since something was taken last.
    fn note(&mut self, at: usize, said: impl FnOnce() -> Vec<Said>) {
        if self.notes {
            self.fault = take(&mut self.fault).and(Fault { at, said: said() });
        }
    }

    /// The part ran apart from what was noted before it (`before`) : when it took nothing, both count.
    fn join(&mut self, start: usize, before: Fault) {
        if self.notes && self.at == start {
            self.fault = before.and(take(&mut self.fault));
        }
    }

    /// Hands the reader to a part.
    pub(super) fn hand<T>(&mut self, part: impl FnOnce(&mut Self) -> Read<T>) -> Read<T> {
        part(self)
    }

    /// Nothing can be read here.
    pub(super) const fn nothing<T>() -> Read<T> {
        Err(Stopped)
    }

    /// The characters which fit, `least` of them at least. `wanted` : their names.
    pub(super) fn run(&mut self, least: bool, wanted: &[&str], fits: impl Fn(char) -> bool) -> Read<&'a str> {
        let rest = self.rest();
        let end = rest.find(|found| !fits(found)).unwrap_or(rest.len());
        if end > 0 {
            self.at += end;
            self.fault = Fault::default();
        }
        let (at, next) = (self.at, self.next());
        self.note(at, || {
            let mut said = vec![Said::Found(next)];
            said.extend(wanted.iter().map(|what| Said::Wanted((*what).to_owned())));
            said
        });
        if end == 0 && least { Err(Stopped) } else { Ok(&rest[..end]) }
    }

    /// One character which fits.
    pub(super) fn any_of(&mut self, wanted: &[&str], fits: impl Fn(char) -> bool) -> Read<char> {
        match self.next() {
            Some(found) if fits(found) => {
                self.at += found.len_utf8();
                self.fault = Fault::default();
                Ok(found)
            }
            found => {
                self.note(self.at, || {
                    let mut said = vec![Said::Found(found)];
                    said.extend(wanted.iter().map(|what| Said::Wanted((*what).to_owned())));
                    said
                });
                Err(Stopped)
            }
        }
    }

    /// This character.
    pub(super) fn one(&mut self, wanted: char) -> Read<()> {
        match self.next() {
            Some(found) if found == wanted => {
                self.at += found.len_utf8();
                self.fault = Fault::default();
                Ok(())
            }
            found => {
                self.note(self.at, || vec![Said::Found(found), Said::Wanted(format!("\"{}\"", written(wanted, '"')))]);
                Err(Stopped)
            }
        }
    }

    /// This word. One which starts right and goes on wrong has taken its start, and its fault is of its first place.
    pub(super) fn word(&mut self, wanted: &str) -> Read<()> {
        let start = self.at;
        for letter in wanted.chars() {
            let found = self.next();
            if found == Some(letter) {
                self.at += letter.len_utf8();
                continue;
            }
            if self.at > start {
                self.fault = Fault::default();
            }
            self.note(start, || {
                let word: String = wanted.chars().map(|letter| written(letter, '"')).collect();
                vec![Said::Found(found), Said::Wanted(format!("\"{word}\""))]
            });
            return Err(Stopped);
        }
        self.fault = Fault::default();
        Ok(())
    }

    /// The first part, or the second one when the first one took nothing.
    pub(super) fn or<T>(
        &mut self,
        first: impl FnOnce(&mut Self) -> Read<T>,
        second: impl FnOnce(&mut Self) -> Read<T>,
    ) -> Read<T> {
        let start = self.at;
        let before = take(&mut self.fault);
        let mut read = first(self);
        if read.is_err() && self.at == start {
            let of_first = take(&mut self.fault);
            read = second(self);
            self.join(start, of_first);
        }
        self.join(start, before);
        read
    }

    /// The first one of some words which stands here.
    pub(super) fn one_of<T: Copy>(&mut self, words: &[(&str, T)]) -> Read<T> {
        let start = self.at;
        let mut before = take(&mut self.fault);
        for (word, means) in words {
            if self.attempt(|it| it.word(word)).is_ok() {
                return Ok(*means);
            }
            before = before.and(take(&mut self.fault));
        }
        self.fault = before;
        debug_assert_eq!(self.at, start);
        Err(Stopped)
    }

    /// A part which gives back what it took when it fails.
    pub(super) fn attempt<T>(&mut self, part: impl FnOnce(&mut Self) -> Read<T>) -> Read<T> {
        let start = self.at;
        let before = take(&mut self.fault);
        let read = part(self);
        if read.is_err() {
            self.at = start;
        }
        self.join(start, before);
        read
    }

    /// A part which takes nothing when it succeeds.
    pub(super) fn ahead<T>(&mut self, part: impl FnOnce(&mut Self) -> Read<T>) -> Read<T> {
        let start = self.at;
        let before = take(&mut self.fault);
        let read = part(self);
        if read.is_ok() {
            self.at = start;
            self.fault = Fault::default();
        }
        self.join(start, before);
        read
    }

    /// A part which has a name : what a fault of its very start wants.
    pub(super) fn named<T>(&mut self, name: &str, part: impl FnOnce(&mut Self) -> Read<T>) -> Read<T> {
        let start = self.at;
        let before = take(&mut self.fault);
        let read = part(self);
        if self.notes && self.at == start && (read.is_err() || !self.fault.said.is_empty()) {
            if self.fault.said.is_empty() {
                self.fault.at = start;
            }
            self.fault.said.retain(|one| !matches!(one, Said::Wanted(_)));
            self.fault.said.push(Said::Wanted(name.to_owned()));
        }
        self.join(start, before);
        read
    }

    /// The part when it is there.
    pub(super) fn maybe<T>(&mut self, part: impl FnOnce(&mut Self) -> Read<T>) -> Read<Option<T>> {
        self.or(|it| part(it).map(Some), |_| Ok(None))
    }

    /// The part as often as it is there.
    pub(super) fn many<T>(&mut self, mut part: impl FnMut(&mut Self) -> Read<T>) -> Read<Vec<T>> {
        let start = self.at;
        let before = take(&mut self.fault);
        let mut found = Vec::new();
        loop {
            let here = self.at;
            // (Each time anew : what the one before could have taken more is not said.)
            self.fault = Fault::default();
            match part(self) {
                Ok(one) if self.at > here => found.push(one),
                Err(Stopped) if self.at > here => return Err(Stopped),
                _ => break,
            }
        }
        self.join(start, before);
        Ok(found)
    }

    /// [`Self::many`] as Haskell's own `many` does it : a fault after the last one says too what that one could have taken more.
    pub(super) fn each<T>(&mut self, mut part: impl FnMut(&mut Self) -> Read<T>) -> Read<Vec<T>> {
        let mut found = Vec::new();
        while let Some(one) = self.maybe(&mut part)? {
            found.push(one);
        }
        Ok(found)
    }

    /// The part once at least, and as often as another one stands between two of them.
    pub(super) fn some<T>(
        &mut self,
        mut part: impl FnMut(&mut Self) -> Read<T>,
        mut between: impl FnMut(&mut Self) -> Read<()>,
    ) -> Read<Vec<T>> {
        let mut found = vec![part(self)?];
        found.append(&mut self.many(|it| {
            between(it)?;
            part(it)
        })?);
        Ok(found)
    }

    /// No such character follows. `only` : the one character it is about, which a fault then names (Parsec does, although it
    /// must not stand there).
    pub(super) fn not_before(&mut self, only: Option<char>, refused: impl Fn(char) -> bool) -> Read<()> {
        match self.next() {
            Some(found) if refused(found) => {
                // (The fault is of the place after it.)
                self.note(self.at + found.len_utf8(), || vec![Said::Refused(found)]);
                Err(Stopped)
            }
            found => {
                self.note(self.at, || {
                    let named = only.map(|only| Said::Wanted(format!("\"{}\"", written(only, '"'))));
                    std::iter::once(Said::Found(found)).chain(named).collect()
                });
                Ok(())
            }
        }
    }

    /// The text ends here.
    pub(super) fn end(&mut self) -> Read<()> {
        self.named("end of input", |it| match it.next() {
            Some(found) => {
                it.note(it.at, || vec![Said::Refused(found)]);
                Err(Stopped)
            }
            None => {
                it.note(it.at, || vec![Said::Found(None)]);
                Ok(())
            }
        })
    }

    /// A part with spaces and tabs around it.
    pub(super) fn spaced<T>(&mut self, part: impl FnOnce(&mut Self) -> Read<T>) -> Read<T> {
        let is_space = |found| matches!(found, ' ' | '\t');
        self.run(false, &[], is_space)?;
        let read = part(self)?;
        self.run(false, &[], is_space)?;
        Ok(read)
    }
}

/// The first one of several parts which can be read ([`Reader::or`]).
macro_rules! either {
    ($reader:expr, $only:expr) => { $reader.hand($only) };
    ($reader:expr, $first:expr, $($next:expr),+ $(,)?) => { $reader.or($first, |it| either!(it, $($next),+)) };
}
pub(super) use either;
