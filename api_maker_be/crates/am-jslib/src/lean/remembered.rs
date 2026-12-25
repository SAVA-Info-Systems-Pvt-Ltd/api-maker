//! What runs of lean code left, remembered for the next runs of the same code.
//!
//! What a run leaves is a function of its code, of `g.res` and of the parts of its request it touched : lean code finds
//! no clock here, nothing of a run outlives it, and a run which asked for chance (`Math.random`) says so. (The runs
//! which are made again with answers stand on the same : code asks the same again.) The engine says of every run which
//! parts of its request it read or set (`run.touched` of `assets/lean.js`). So a run whose request is the same in each
//! of those parts would read the same, take the same ways, and leave the same : it is not made, what the other one left
//! is given. A custom API which reads nothing of its request leaves the same each time ; so does a hook which looks at
//! who calls, for the calls of one caller.
//!
//! What is remembered is an engine's own (one account, one thread), has a size ([`MOST_BYTES`]), and goes with the
//! engine. Code whose requests are never the same twice is found out ([`WORTH_IT_AFTER`]) : nothing is looked up nor
//! kept for it for a while, and its runs cost what they always did.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasher as _, Hash as _, Hasher as _};
use std::rc::Rc;

use super::{Head, MOST_CLOSED, Outcome, Parts, Piece, Said, Shown, UNKNOWN};

/// The longest text of what a run touched, and of what it left, which is kept.
const LONGEST: usize = 4096;
/// The most an engine keeps of what runs touched and left : all of it goes when there is more.
const MOST_BYTES: usize = 64 * 1024;
/// How many different sets of parts the runs of one kind are remembered by (code which reads more of some requests than
/// of others) : what touched yet another set is not kept.
const MOST_SETS: usize = 4;
/// After this many looks for a kind of run it is found out whether they are worth it : one of four found something.
const WORTH_IT_AFTER: u32 = 64;
/// For how many runs nothing is looked up nor kept once they are not.
const REST: u32 = 4096;

/// What a run is, but for what its request says : its pieces and the form of its request (by the numbers the engine
/// knows them by), how it is run (`flags` of `start` in `assets/lean.js`), and its `g.res`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Kind<'a> {
    pub(super) list: i32,
    pub(super) form: i32,
    pub(super) flags: i32,
    pub(super) hands_back: bool,
    pub(super) res: &'a str,
}

/// The runs of one kind.
struct Runs {
    /// `res` of the [`Kind`], whose other fields are `of`.
    res: Box<str>,
    of: (i32, i32, i32, bool),
    /// The sets of parts runs of this kind touched : a bit for the place of each part.
    sets: Vec<i32>,
    /// What they left, under a hash of the set and of what those parts said ([`said_of`]), and each with the two.
    left: HashMap<u64, Vec<(i32, Box<str>, Outcome)>>,
    looks: u32,
    found: u32,
    /// How many runs of this kind nothing is looked up for yet.
    rests: u32,
}

impl Runs {
    fn is(&self, kind: &Kind<'_>) -> bool {
        self.of == (kind.list, kind.form, kind.flags, kind.hands_back) && *self.res == *kind.res
    }
}

/// What an engine remembers.
#[derive(Default)]
pub(super) struct Remembered {
    kinds: HashMap<u64, Vec<Runs>>,
    bytes: usize,
    #[cfg(test)]
    pub(super) given: u64,
}

impl Remembered {
    /// What a run of this kind left whose request said the same in all it touched.
    pub(super) fn look(&mut self, kind: &Kind<'_>, shown: &[Shown<'_>], read: &ReadParts) -> Option<Outcome> {
        let runs = self.kinds.get_mut(&hash(kind))?.iter_mut().find(|runs| runs.is(kind))?;
        if runs.rests > 0 {
            runs.rests -= 1;
            return None;
        }
        runs.looks += 1;
        let found = runs.sets.iter().find_map(|set| {
            let said = said_of(*set, shown, read)?;
            let under = runs.left.get(&hash(&(*set, said.as_str())))?;
            under.iter().find(|(of, was, _)| of == set && **was == *said).map(|(_, _, left)| left.clone())
        });
        runs.found += u32::from(found.is_some());
        if runs.looks >= WORTH_IT_AFTER {
            if runs.found.saturating_mul(4) < runs.looks {
                runs.rests = REST;
                self.bytes = self.bytes.saturating_sub(runs.forget());
            }
            (runs.looks, runs.found) = (0, 0);
        }
        #[cfg(test)]
        {
            self.given += u64::from(found.is_some());
        }
        found
    }

    /// Keeps what a run left, by the parts it touched.
    pub(super) fn keep(
        &mut self,
        kind: &Kind<'_>,
        shown: &[Shown<'_>],
        read: &ReadParts,
        touched: i32,
        left: &Outcome,
    ) {
        if matches!(left, Outcome::GivenUp(_)) {
            return;
        }
        let under = self.kinds.entry(hash(kind)).or_default();
        let at = under.iter().position(|runs| runs.is(kind)).unwrap_or_else(|| {
            under.push(Runs {
                res: kind.res.into(),
                of: (kind.list, kind.form, kind.flags, kind.hands_back),
                sets: Vec::new(),
                left: HashMap::new(),
                looks: 0,
                found: 0,
                rests: 0,
            });
            under.len() - 1
        });
        let runs = &mut under[at];
        if runs.rests > 0 {
            return;
        }
        // Chance, or a part which has no bit : no other run is known to leave the same.
        if touched & UNKNOWN != 0 {
            runs.rests = REST;
            return;
        }
        if !runs.sets.contains(&touched) && runs.sets.len() >= MOST_SETS {
            return;
        }
        let Some(said) = said_of(touched, shown, read) else { return };
        let size = said.len() + size_of(left);
        if size > LONGEST {
            return;
        }
        if !runs.sets.contains(&touched) {
            runs.sets.push(touched);
        }
        let same = runs.left.entry(hash(&(touched, said.as_str()))).or_default();
        if same.iter().any(|(of, was, _)| *of == touched && **was == *said) {
            return;
        }
        same.push((touched, said.into_boxed_str(), left.clone()));
        self.bytes += size;
        if self.bytes > MOST_BYTES {
            for runs in self.kinds.values_mut().flatten() {
                runs.forget();
            }
            self.bytes = 0;
        }
    }
}

#[cfg(test)]
impl Remembered {
    /// How many runs nothing is looked up for yet, of the kind which rests longest.
    pub(super) fn rests(&self) -> u32 {
        self.kinds.values().flatten().map(|runs| runs.rests).max().unwrap_or(0)
    }

    /// How much is kept.
    pub(super) fn bytes(&self) -> usize {
        self.bytes
    }
}

impl Runs {
    /// Lets go of what the runs left : how much that was.
    fn forget(&mut self) -> usize {
        self.sets = Vec::new();
        std::mem::take(&mut self.left).into_values().flatten().map(|(_, said, left)| said.len() + size_of(&left)).sum()
    }
}

/// About how much what a run left holds.
fn size_of(left: &Outcome) -> usize {
    let of_calls = |calls: &[super::Ask]| calls.iter().map(|ask| ask.api.len() + ask.args.len() + 64).sum::<usize>();
    let held = match left {
        Outcome::Done { changed, res, calls, logged, .. } => {
            let logs = logged.iter().flat_map(|logged| &logged.logs);
            changed.as_ref().map_or(0, String::len)
                + res.json().len()
                + of_calls(calls)
                + logs.map(|(_, texts)| texts.iter().map(|text| text.len() + 32).sum::<usize>()).sum::<usize>()
        }
        Outcome::Asks(calls) => of_calls(calls),
        Outcome::GivenUp(_) => 0,
    };
    held + 256
}

fn hash(of: &impl std::hash::Hash) -> u64 {
    foldhash::fast::FixedState::default().hash_one(of)
}

/// The hash the pieces of a run are found under.
pub(super) fn hash_of_list(pieces: &[Piece<'_>], at_once: bool) -> u64 {
    let mut hasher = foldhash::fast::FixedState::default().build_hasher();
    at_once.hash(&mut hasher);
    for piece in pieces {
        (piece.key, piece.keeps_on, piece.has_map).hash(&mut hasher);
    }
    hasher.finish()
}

/// The hash the form of a request is found under.
pub(super) fn hash_of_form(shown: &[Shown<'_>]) -> u64 {
    let mut hasher = foldhash::fast::FixedState::default().build_hasher();
    for part in shown {
        (part.name, matches!(part.said, Said::Later)).hash(&mut hasher);
    }
    hasher.finish()
}

/// What the parts of a set say in a request, as one text : two requests of one form have the same text when each of
/// those parts is the same in both, and only then (every part says how long it is). `None` for what is not held against
/// another request : a long text, a value the engine is told as JSON of all the parts ([`Said::Other`]).
fn said_of(set: i32, shown: &[Shown<'_>], read: &ReadParts) -> Option<String> {
    use std::fmt::Write as _;

    let mut said = String::new();
    // (A place beyond the parts of the request is one the engine makes when it is not there : the same for its form.)
    for (_, part) in shown.iter().enumerate().take(MOST_CLOSED).filter(|(at, _)| (set >> at) & 1 == 1) {
        // Writing into a String never fails.
        let _ = match part.said {
            Said::Later => {
                read.say(part.name, &mut said)?;
                Ok(())
            }
            Said::Text(text) if text.len() > LONGEST => return None,
            Said::Text(text) => write!(said, "t{}:{text}", text.len()),
            Said::Number(number) => write!(said, "n{:x};", number.to_bits()),
            Said::Flag(flag) => write!(said, "f{}", u8::from(flag)),
            Said::Nothing => write!(said, "0"),
            Said::Other => return None,
        };
        if said.len() > LONGEST {
            return None;
        }
    }
    Some(said)
}

/// The parts of a request as they were read once : what is looked up of a run is what the run would read, so nothing is
/// written as JSON twice for a run which is made after all.
pub(super) struct ReadParts {
    of: Rc<dyn Parts>,
    /// The parts which were read, by their name.
    texts: RefCell<Vec<(Box<str>, Text)>>,
}

/// A part as JSON.
enum Text {
    /// The request has no such part.
    Nothing,
    Short(String),
    /// Longer than [`LONGEST`] : it is held against no other request. The text itself, until the run takes it.
    Long(Option<String>),
}

impl ReadParts {
    pub(super) fn of(parts: &Rc<dyn Parts>) -> Self {
        Self { of: Rc::clone(parts), texts: RefCell::default() }
    }

    fn read(&self, name: &str) -> Text {
        match self.of.part(name) {
            None => Text::Nothing,
            Some(text) if text.len() > LONGEST => Text::Long(Some(text)),
            Some(text) => Text::Short(text),
        }
    }

    /// Appends what a part says ([`said_of`]) : read now, unless it was. `None` for a long one.
    fn say(&self, name: &str, said: &mut String) -> Option<()> {
        use std::fmt::Write as _;

        let mut texts = self.texts.borrow_mut();
        let at = texts.iter().position(|(of, _)| **of == *name).unwrap_or_else(|| {
            texts.push((name.into(), self.read(name)));
            texts.len() - 1
        });
        match &texts[at].1 {
            Text::Nothing => said.push('u'),
            // (Writing into a String never fails.)
            Text::Short(text) => drop(write!(said, "j{}:{text}", text.len())),
            Text::Long(_) => return None,
        }
        Some(())
    }
}

impl Parts for ReadParts {
    fn head(&self) -> Head {
        self.of.head()
    }

    fn part(&self, key: &str) -> Option<String> {
        let mut texts = self.texts.borrow_mut();
        let at = texts.iter().position(|(of, _)| **of == *key).unwrap_or_else(|| {
            texts.push((key.into(), self.read(key)));
            texts.len() - 1
        });
        match &mut texts[at].1 {
            Text::Nothing => None,
            Text::Short(text) => Some(text.clone()),
            // A run takes it once, and seldom asks again (a part which is set before it is read).
            Text::Long(text) => text.take().or_else(|| self.of.part(key)),
        }
    }

    fn shown<'a>(&'a self, into: &mut Vec<Shown<'a>>) -> bool {
        self.of.shown(into)
    }
}
