//! The code of stored documents (a custom API, a hook), as every run of it has it.
//!
//! The documents of API Maker's own data are kept while they do not change ([`am_meta::MetaStore`]) : a call finds its API
//! as the very document the call before it found. So the text of its code and its source map are made once of a document
//! ([`Text`], which reads them), and are found again by the document and by where they are in it : a call reads nothing of
//! the code, however long it is. A document which changed is read anew. It is another document then, and its code is read
//! once more, by the first call which meets it.

use std::sync::{Arc, LazyLock, Weak};

use am_sandbox::{Kept, Text};
use bson::{Bson, Document};
use parking_lot::RwLock;

use crate::FastMap;

/// What holds code : a stored document, or one inside of it (a hook of a version of a custom API).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Holder<'a> {
    document: &'a Document,
    /// The stored document it is, or is inside of ([`Holder::each`] is the only way to one). `None` for one which is not
    /// stored.
    stored: Option<&'a Arc<Document>>,
}

impl<'a> Holder<'a> {
    /// A stored document.
    pub(crate) fn stored(document: &'a Arc<Document>) -> Self {
        Self { document, stored: Some(document) }
    }

    /// A document which is stored nowhere as it is : a hook code of the request changed. Its code is read whenever it is
    /// asked for.
    pub(crate) fn changed(document: &'a Document) -> Self {
        Self { document, stored: None }
    }

    /// The document.
    pub(crate) fn document(self) -> &'a Document {
        self.document
    }

    /// The documents of a list it has (`preHooks`).
    pub(crate) fn each(self, list: &str) -> impl Iterator<Item = Self> + use<'a> {
        let items = self.document.get_array(list).map(Vec::as_slice).unwrap_or_default();
        items.iter().filter_map(Bson::as_document).map(move |document| Self { document, ..self })
    }

    /// A text it has (`hookCodeJS`).
    pub(crate) fn text(self, field: &str) -> Option<Text> {
        let text = self.document.get_str(field).ok()?;
        let Some(stored) = self.stored else { return Some(text.into()) };
        // (Where a text is in its document says which one it is : a document which is stored stays as it is.)
        Some(TEXTS.of([Some(stored)], text.as_ptr() as usize, || text.into()))
    }
}

/// A part of `g.req` which is made of stored documents (the hooks which follow an API), as `make` makes it.
pub(crate) fn part_of(documents: [Option<&Arc<Document>>; 4], make: impl FnOnce() -> Kept) -> Kept {
    PARTS.of(documents, 0, make)
}

/// Lets go of what was made of documents which are gone : for a loop of the process, every minute.
pub(crate) fn forget_gone() {
    TEXTS.0.write().forget_gone();
    PARTS.0.write().forget_gone();
}

static TEXTS: LazyLock<Made<Text, 1>> = LazyLock::new(Made::default);
static PARTS: LazyLock<Made<Kept, 4>> = LazyLock::new(Made::default);

/// What was made of `N` stored documents : it is made once, while they are there.
struct Made<V, const N: usize>(RwLock<All<V, N>>);

struct All<V, const N: usize> {
    known: FastMap<Place<N>, (Documents<N>, V)>,
    /// How many were left when the ones were looked for last whose documents are gone.
    left: usize,
}

/// Where the documents are in memory, and which part of them something was made of.
type Place<const N: usize> = ([usize; N], usize);
/// The documents, by references which count for nothing. They keep the places of their documents : no other one gets there
/// as long as something is known of these.
type Documents<const N: usize> = [Option<Weak<Document>>; N];

/// Below so many a new one does not look for the ones whose documents are gone.
const MANY: usize = 128;

impl<V, const N: usize> Default for Made<V, N> {
    fn default() -> Self {
        Self(RwLock::new(All { known: FastMap::default(), left: 0 }))
    }
}

impl<V: Clone, const N: usize> Made<V, N> {
    /// What was made of `part` of these documents, else what `make` makes of it now.
    fn of(&self, documents: [Option<&Arc<Document>>; N], part: usize, make: impl FnOnce() -> V) -> V {
        let place = (documents.map(|document| document.map_or(0, |document| Arc::as_ptr(document) as usize)), part);
        if let Some((_, made)) = self.0.read().known.get(&place) {
            return made.clone();
        }
        let made = make();
        let mut all = self.0.write();
        if all.known.len() >= MANY.max(2 * all.left) {
            all.forget_gone();
        }
        // (Another call may have made it meanwhile : the first one is the one.)
        let of = documents.map(|document| document.map(Arc::downgrade));
        all.known.entry(place).or_insert((of, made)).1.clone()
    }
}

impl<V, const N: usize> All<V, N> {
    fn forget_gone(&mut self) {
        self.known.retain(|_, (of, _)| of.iter().flatten().all(|document| document.strong_count() > 0));
        self.left = self.known.len();
    }
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    fn api(says: &str) -> Arc<Document> {
        let hook = |name: &str| doc! { "name": name, "hookCodeJS": format!("{says} {name}"), "hookCodeMap": 5 };
        Arc::new(doc! {
            "functionCodeJS": format!("return '{says}';"), "functionCodeMap": "{}", "nothing": "", "count": 5,
            "versions": [{ "preHooks": [hook("a"), "no hook", hook("b")] }, { "name": "without hooks" }, { "preHooks": "no list" }],
        })
    }

    #[test]
    fn the_texts_of_a_stored_document_are_made_once() {
        let document = api("one");
        let holder = Holder::stored(&document);
        let code = holder.text("functionCodeJS").expect("its code");
        assert_eq!(&*code, "return 'one';");
        assert!(holder.text("functionCodeJS").is_some_and(|again| again.is(&code)));
        assert_eq!(holder.text("functionCodeMap").as_deref(), Some("{}"));
        assert_eq!(holder.text("nothing").as_deref(), Some(""));
        assert_eq!((holder.text("count"), holder.text("missing")), (None, None), "no text");
        // What is inside of it, in its order : each text is the one of its own document.
        let hooks = || holder.each("versions").flat_map(|version| version.each("preHooks")).collect::<Vec<_>>();
        let codes = |hooks: Vec<Holder<'_>>| hooks.iter().map(|hook| hook.text("hookCodeJS")).collect::<Vec<_>>();
        let first = codes(hooks());
        assert_eq!(first.iter().flatten().map(|code| &**code).collect::<Vec<_>>(), ["one a", "one b"]);
        assert!(first.iter().flatten().zip(codes(hooks()).iter().flatten()).all(|(first, again)| again.is(first)));
        assert!(hooks().iter().all(|hook| hook.text("hookCodeMap").is_none()));
        assert_eq!(hooks()[1].document().get_str("name").ok(), Some("b"));
        // One which is not stored is read as it is.
        let changed = doc! { "hookCodeJS": "one a" };
        assert_eq!(Holder::changed(&changed).text("hookCodeJS").as_deref(), Some("one a"));
    }

    /// A document which changed is read anew : its code is the new one at once, and who still has the old document has the
    /// old code.
    #[test]
    fn a_document_which_was_read_anew_has_the_code_it_has() {
        let (before, same, after) = (api("before"), api("before"), api("after"));
        let code = |document: &Arc<Document>| Holder::stored(document).text("functionCodeJS").expect("its code");
        assert_eq!((&*code(&before), &*code(&after)), ("return 'before';", "return 'after';"));
        assert_eq!(&*code(&before), "return 'before';");
        // Read anew without a change of its code : one text in the process.
        assert!(code(&same).is(&code(&before)));
    }

    /// Documents come and go, and the next one is often where the last one was : none is ever taken for another.
    #[test]
    fn no_document_is_taken_for_one_which_was_there_before() {
        for number in 0..2000 {
            let says = format!("number {number}");
            let document = api(&says);
            let holder = Holder::stored(&document);
            assert_eq!(holder.text("functionCodeJS").as_deref(), Some(format!("return '{says}';").as_str()));
            let hook = holder.each("versions").flat_map(|version| version.each("preHooks")).next();
            assert_eq!(hook.and_then(|hook| hook.text("hookCodeJS")).as_deref(), Some(format!("{says} a").as_str()));
        }
    }

    #[test]
    fn what_was_made_of_documents_goes_with_them() {
        let made: Made<usize, 4> = Made::default();
        let count = std::cell::Cell::new(0);
        let make = || {
            count.set(count.get() + 1);
            count.get()
        };
        let (one, two) = (api("one"), api("two"));
        assert_eq!(made.of([Some(&one), None, None, Some(&two)], 0, make), 1);
        assert_eq!(made.of([Some(&one), None, None, Some(&two)], 0, make), 1, "made once");
        // Others of the documents, at another place among them, or another part of them, is something else.
        assert_eq!(made.of([Some(&one), None, None, None], 0, make), 2);
        assert_eq!(made.of([None, Some(&one), None, Some(&two)], 0, make), 3);
        assert_eq!(made.of([Some(&one), None, None, None], 7, make), 4);
        // One which is gone takes what was made of it along, and leaves the rest.
        drop(two);
        made.0.write().forget_gone();
        assert_eq!(made.0.read().known.len(), 2);
        assert_eq!(made.of([Some(&one), None, None, None], 0, make), 2);
        drop(one);
        // Without a minute in between, too : many which come and go leave few.
        for _ in 0..10 * MANY {
            made.of([Some(&api("comes and goes")), None, None, None], 0, make);
        }
        assert!(made.0.read().known.len() <= MANY + 1, "{} are left", made.0.read().known.len());
    }
}
