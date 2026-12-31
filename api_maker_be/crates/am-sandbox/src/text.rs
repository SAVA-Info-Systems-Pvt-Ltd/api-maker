//! A text many hold at once : the code of an API, its source map.
//!
//! The code of an account goes with every call of its API, from the document it is stored in to the link of the runner
//! which runs it, and it can be hundreds of kilobytes long. A call which copies it, or reads it from end to end, costs
//! what the code is long : 113 KB of it cost a small server, whose processor has half a megabyte of fast memory, as much
//! as all the rest of the call. So nobody on that way reads it. This process holds one copy of a text ([`Text`]) : who
//! has it has a reference, its hash was made when the text was, and two references to one copy are the same text without
//! a look at it.

use std::collections::HashMap;
use std::fmt;
use std::hash::{BuildHasher as _, Hash, Hasher};
use std::ops::Deref;
use std::sync::{Arc, LazyLock, Weak};

use parking_lot::Mutex;

/// A text this process holds one copy of, for as long as somebody has it.
///
/// It is made of a text with `from`, which reads that text to find the copy which is there. From then on nothing about
/// it depends on its length : neither a clone, nor its hash, nor whether it is another one.
#[derive(Clone)]
pub struct Text(Arc<Held>);

struct Held {
    hash: u64,
    text: Box<str>,
}

/// The texts somebody has, by their hash. A reference which counts for nothing : a text goes with the last one who has it.
#[derive(Default)]
struct Texts {
    held: HashMap<u64, Weak<Held>, foldhash::fast::RandomState>,
    /// How many were left when the ones nobody has any more were taken out last.
    left: usize,
}

static TEXTS: LazyLock<Mutex<Texts>> = LazyLock::new(Mutex::default);
/// Below so many texts nobody looks for the ones which are gone.
const FEW: usize = 256;

impl Text {
    /// The copy which is there of a text, else one made of it now.
    fn of(text: impl Deref<Target = str> + Into<Box<str>>) -> Self {
        let hash = foldhash::fast::FixedState::default().hash_one(&*text);
        // (It is held against the text once nothing is locked : a text can be long.)
        let there = TEXTS.lock().held.get(&hash).and_then(Weak::upgrade);
        if let Some(there) = there.filter(|there| *there.text == *text) {
            return Self(there);
        }
        let made = Self(Arc::new(Held { hash, text: text.into() }));
        let mut texts = TEXTS.lock();
        // Another thread may have made it meanwhile : its copy is the one.
        if let Some(first) = texts.held.get(&hash).and_then(Weak::upgrade).map(Self)
            && first == made
        {
            return first;
        }
        if texts.held.len() >= FEW.max(2 * texts.left) {
            texts.held.retain(|_, text| text.strong_count() > 0);
            texts.left = texts.held.len();
        }
        texts.held.insert(hash, Arc::downgrade(&made.0));
        made
    }

    /// Whether both are the one copy of a text : nothing was copied between the two.
    #[must_use]
    pub fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// The text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0.text
    }
}

impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self::of(text)
    }
}

impl From<String> for Text {
    fn from(text: String) -> Self {
        Self::of(text)
    }
}

impl Default for Text {
    fn default() -> Self {
        Self::of("")
    }
}

impl Deref for Text {
    type Target = str;

    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl PartialEq for Text {
    fn eq(&self, other: &Self) -> bool {
        // (There are two copies of one text only while another text of the same hash is held : they are read then.)
        self.is(other) || (self.0.hash == other.0.hash && self.0.text == other.0.text)
    }
}

impl Eq for Text {}

/// The hash which was made when the text was. (Not the one of a `str` : a text is looked up by another one, never by a
/// `str`.)
impl Hash for Text {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(self.0.hash);
    }
}

impl fmt::Debug for Text {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), formatter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_holds_one_copy_of_a_text() {
        let code = "module.exports = async (g) => g.req.body;";
        let first = Text::from(code);
        // However it is made, and whoever makes it.
        for same in [first.clone(), Text::from(code), Text::from(code.to_owned())] {
            assert!(same.is(&first) && same == first);
        }
        let elsewhere: Vec<Text> = std::thread::scope(|scope| {
            let makers: Vec<_> = (0..8).map(|_| scope.spawn(|| Text::from(code))).collect();
            makers.into_iter().map(|maker| maker.join().expect("made")).collect()
        });
        assert!(elsewhere.iter().all(|same| same.is(&first)));
        // It is read as the text it is.
        assert_eq!((&*first, first.as_str(), first.len()), (code, code, code.len()));
        assert_eq!(format!("{first:?}"), format!("{code:?}"));
        assert_eq!(&*Text::default(), "");
        // Another text is another one, however little it differs.
        let other = Text::from(format!("{code} "));
        assert!(other != first && !other.is(&first));
    }

    /// Threads which make a text no one has yet, all at once : they have one copy of it afterwards.
    #[test]
    fn a_text_which_is_made_by_many_at_once_is_one() {
        for round in 0..50 {
            let code = format!("round {round} : {}", "x".repeat(10_000));
            let start = std::sync::Barrier::new(8);
            let made: Vec<Text> = std::thread::scope(|scope| {
                let maker = || {
                    start.wait();
                    Text::from(code.as_str())
                };
                let makers: Vec<_> = (0..8).map(|_| scope.spawn(maker)).collect();
                makers.into_iter().map(|maker| maker.join().expect("made")).collect()
            });
            assert!(made.iter().all(|same| same.is(&made[0]) && **same == *code), "round {round}");
        }
    }

    #[test]
    fn its_hash_is_the_one_it_was_made_with() {
        let hash = |text: &Text| foldhash::fast::FixedState::default().hash_one(text);
        let (one, other) = (Text::from("one"), Text::from("other"));
        assert_eq!(hash(&one), hash(&Text::from("one")));
        assert_ne!(hash(&one), hash(&other));
        let by_text: HashMap<Text, i32> = HashMap::from([(one.clone(), 1), (other, 2)]);
        assert_eq!((by_text.get(&one), by_text.get(&Text::from("neither"))), (Some(&1), None));
    }

    /// Two texts of one hash : both are what they are, and neither is taken for the other.
    #[test]
    fn two_texts_of_one_hash_are_two() {
        let held = |hash: u64, text: &str| Text(Arc::new(Held { hash, text: text.into() }));
        let (one, other) = (held(7, "one"), held(7, "other"));
        assert_ne!(one, other);
        assert_eq!(one, held(7, "one"), "another copy of it");
        let by_text: HashMap<Text, i32> = HashMap::from([(one.clone(), 1), (other.clone(), 2)]);
        assert_eq!((by_text.get(&one), by_text.get(&other)), (Some(&1), Some(&2)));
    }

    #[test]
    fn a_text_nobody_has_any_more_is_not_kept() {
        let code = format!("gone soon : {}", uuid::Uuid::new_v4());
        let text = Text::from(code.as_str());
        let kept = Arc::downgrade(&text.0);
        drop(text);
        assert_eq!(kept.strong_count(), 0, "the list of the texts keeps none");
        // Made again it is a text as any other.
        let again = Text::from(code.as_str());
        assert!(again.is(&Text::from(code)));
        // The places of the ones which are gone are given back : many which come and go leave few.
        for number in 0..5000 {
            drop(Text::from(format!("comes and goes {number}")));
        }
        let places = TEXTS.lock().held.len();
        assert!(places < 5000, "{places} places");
        assert!(again.is(&Text::from(&*again)), "one which somebody has stays the one");
    }
}
