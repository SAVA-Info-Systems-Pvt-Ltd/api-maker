//! Reads of API Maker's own collections, from its store (`am-internal-db` : MongoDB or the embedded store).

use std::sync::Arc;

use am_internal_db::{Store, StoreOptions};
use bson::{Bson, Document};
use futures_util::TryStreamExt as _;

use crate::cache::{Cached, MetaCache};
use crate::single_flight::SingleFlight;

/// Why a read failed.
#[derive(Debug, Clone, thiserror::Error)]
pub enum Error {
    /// The store refused the URL, or the query.
    #[error("the store of API Maker : {0}")]
    Store(am_internal_db::Error),
    /// The task of a read ended without an answer.
    #[error("a read of '{0}' was interrupted")]
    Interrupted(String),
}

impl From<am_internal_db::Error> for Error {
    fn from(error: am_internal_db::Error) -> Self {
        Self::Store(error)
    }
}

/// The documents matching a filter, shared with every reader of the same filter.
pub type Documents = Arc<[Arc<Document>]>;

/// API Maker's own data, with its cache.
#[derive(Debug)]
pub struct MetaStore {
    database: Store,
    cache: Arc<MetaCache>,
    flights: SingleFlight<Result<Cached, Error>>,
}

impl MetaStore {
    /// Opens the store a URL names : `sqlite:data/api_maker.db` (embedded) or `mongodb://…/api_maker` (the
    /// connection to MongoDB is made on first use).
    ///
    /// # Errors
    ///
    /// A URL of another kind, a MongoDB URL without a database, an embedded file which is not there (unless
    /// [`StoreOptions::create`]), of a newer format, or marked as moved.
    pub async fn connect(url: &str, options: &StoreOptions) -> Result<Self, Error> {
        Ok(Self::new(Store::open(url, options).await?))
    }

    /// A cache on a store which is open already.
    #[must_use]
    pub fn new(database: Store) -> Self {
        Self { database, cache: Arc::new(MetaCache::new()), flights: SingleFlight::new() }
    }

    /// [`MetaStore::new`], with a cache which keeps so much of each collection.
    #[must_use]
    pub fn with_limits(database: Store, limits: crate::cache::Limits) -> Self {
        Self { database, cache: Arc::new(MetaCache::with_limits(limits)), flights: SingleFlight::new() }
    }

    /// Asks the store whether it is there.
    ///
    /// # Errors
    ///
    /// When the store can not be reached, or refuses the credentials.
    pub async fn ping(&self) -> Result<(), Error> {
        self.database.ping().await?;
        Ok(())
    }

    /// The store (the name stays : the engine calls it the database of API Maker).
    #[must_use]
    pub fn database(&self) -> &Store {
        &self.database
    }

    /// The cache, to invalidate it when another process says so.
    #[must_use]
    pub fn cache(&self) -> &Arc<MetaCache> {
        &self.cache
    }

    /// The first document of `collection` matching `filter`, from the cache when it was read before.
    ///
    /// # Errors
    ///
    /// When MongoDB fails. A failure is not cached.
    pub async fn find_one(&self, collection: &str, filter: Document) -> Result<Option<Arc<Document>>, Error> {
        match self.cached(collection, "one".to_owned(), filter, Read::One(None)).await? {
            Cached::One(document) => Ok(document),
            Cached::Many(documents) => Ok(documents.first().cloned()),
        }
    }

    /// Every document of `collection` matching `filter`, in the order of the collection, from the cache when it
    /// was read before.
    ///
    /// # Errors
    ///
    /// When MongoDB fails. A failure is not cached.
    pub async fn find(&self, collection: &str, filter: Document) -> Result<Documents, Error> {
        match self.cached(collection, "many".to_owned(), filter, Read::Many(None)).await? {
            Cached::Many(documents) => Ok(documents),
            Cached::One(document) => Ok(document.into_iter().collect()),
        }
    }

    /// [`MetaStore::find`] with the fields of a projection of MongoDB : what the database gives for it is
    /// cached under the filter and the projection together.
    ///
    /// # Errors
    ///
    /// When MongoDB fails. A failure is not cached.
    pub async fn find_projected(
        &self,
        collection: &str,
        filter: Document,
        projection: Document,
    ) -> Result<Documents, Error> {
        let operation = query_key("many projected", &projection);
        match self.cached(collection, operation, filter, Read::Many(Some(projection))).await? {
            Cached::Many(documents) => Ok(documents),
            Cached::One(document) => Ok(document.into_iter().collect()),
        }
    }

    /// [`MetaStore::find_one`] with the fields of a projection of MongoDB, see [`MetaStore::find_projected`].
    ///
    /// # Errors
    ///
    /// When MongoDB fails. A failure is not cached.
    pub async fn find_one_projected(
        &self,
        collection: &str,
        filter: Document,
        projection: Document,
    ) -> Result<Option<Arc<Document>>, Error> {
        let operation = query_key("one projected", &projection);
        match self.cached(collection, operation, filter, Read::One(Some(projection))).await? {
            Cached::One(document) => Ok(document),
            Cached::Many(documents) => Ok(documents.first().cloned()),
        }
    }

    async fn cached(&self, collection: &str, operation: String, filter: Document, read: Read) -> Result<Cached, Error> {
        // The key of the read is written into a text this thread keeps : a read which is answered from the cache,
        // as nearly every one is, makes no text of its own. Only a read which goes to the database takes a copy.
        let looked_up = KEY.with_borrow_mut(|key| {
            key.clear();
            push_query_key(key, &operation, &filter);
            let looked_up = self.cache.get(collection, key).ok_or_else(|| key.clone());
            // A filter with a long text in it does not leave the thread with a long text for good.
            if key.capacity() > MOST_KEY_KEPT {
                key.clear();
                key.shrink_to_fit();
            }
            looked_up
        });
        let key = match looked_up {
            Ok(answer) => return Ok(answer),
            Err(key) => key,
        };

        // Readers of the same generation share one query. One who comes after an invalidation never joins a query
        // which started before it.
        let generation = self.cache.generation(collection);
        let flight_key = format!("{collection}\u{1}{generation}\u{1}{key}");
        let answer = self
            .flights
            .run(&flight_key, || {
                let database = self.database.clone();
                let cache = Arc::clone(&self.cache);
                let collection = collection.to_owned();
                async move {
                    let answer = read.run(&database, &collection, filter).await?;
                    cache.insert(&collection, key, answer.clone(), generation);
                    Ok(answer)
                }
            })
            .await;
        answer.unwrap_or_else(|| Err(Error::Interrupted(collection.to_owned())))
    }
}

thread_local! {
    /// Where a thread writes the key of the read it looks up ([`MetaStore::cached`]).
    static KEY: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// The most room the key of a thread keeps between two reads, in bytes.
const MOST_KEY_KEPT: usize = 16 * 1024;

/// A read of one document or of all of them, with the projection it asks for.
#[derive(Debug, Clone)]
enum Read {
    One(Option<Document>),
    Many(Option<Document>),
}

impl Read {
    async fn run(self, database: &Store, collection: &str, filter: Document) -> Result<Cached, Error> {
        let collection = database.collection::<Document>(collection);
        Ok(match self {
            Self::One(projection) => {
                let mut read = collection.find_one(filter);
                if let Some(projection) = projection {
                    read = read.projection(projection);
                }
                Cached::One(read.await?.map(Arc::new))
            }
            Self::Many(projection) => {
                let mut read = collection.find(filter);
                if let Some(projection) = projection {
                    read = read.projection(projection);
                }
                let documents: Vec<Arc<Document>> = read.await?.map_ok(Arc::new).try_collect().await?;
                Cached::Many(documents.into())
            }
        })
    }
}

/// A key which two filters share only when they are the same query. Every value carries its type, so the text
/// `"5"` and the number `5`, or an id and its hex text, never meet; and every name and text carries its length,
/// so no text, whatever it contains, can be read as the border of the next field. Top level fields are sorted,
/// callers write the same filter in different orders.
fn query_key(operation: &str, filter: &Document) -> String {
    let mut key = String::with_capacity(64);
    push_query_key(&mut key, operation, filter);
    key
}

/// [`query_key`], written at the end of `key`.
fn push_query_key(key: &mut String, operation: &str, filter: &Document) {
    key.push_str(operation);
    // The fields in the order of their names. A filter of a few fields, as nearly all are, is sorted where it
    // stands : no list is made for it.
    const FEW: usize = 8;
    if filter.len() <= FEW {
        let mut few: [Option<(&String, &Bson)>; FEW] = [None; FEW];
        for (place, field) in few.iter_mut().zip(filter) {
            *place = Some(field);
        }
        let fields = &mut few[..filter.len()];
        fields.sort_unstable_by_key(|field| field.map(|(name, _)| name));
        for (name, value) in fields.iter().flatten() {
            push_text(key, 'f', name);
            push_typed(key, value);
        }
        return;
    }
    let mut fields: Vec<(&String, &Bson)> = filter.iter().collect();
    fields.sort_unstable_by_key(|(name, _)| *name);
    for (name, value) in fields {
        push_text(key, 'f', name);
        push_typed(key, value);
    }
}

/// `<tag><length>:<text>`
fn push_text(key: &mut String, tag: char, text: &str) {
    key.push(tag);
    key.push_str(itoa::Buffer::new().format(text.len()));
    key.push(':');
    key.push_str(text);
}

/// `<tag><number>;`
fn push_number(key: &mut String, tag: char, number: i64) {
    key.push(tag);
    key.push_str(itoa::Buffer::new().format(number));
    key.push(';');
}

fn push_typed(key: &mut String, value: &Bson) {
    match value {
        Bson::String(text) => push_text(key, 's', text),
        Bson::Boolean(flag) => key.push_str(if *flag { "btrue;" } else { "bfalse;" }),
        Bson::Int32(number) => push_number(key, 'n', i64::from(*number)),
        Bson::Int64(number) => push_number(key, 'n', *number),
        Bson::Double(number) => {
            key.push('n');
            key.push_str(&am_value::js::number::number_to_string(*number));
            key.push(';');
        }
        Bson::ObjectId(id) => {
            const DIGITS: &[u8; 16] = b"0123456789abcdef";
            key.push('i');
            for byte in id.bytes() {
                key.push(char::from(DIGITS[usize::from(byte >> 4)]));
                key.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
            }
            key.push(';');
        }
        Bson::DateTime(date) => push_number(key, 'd', date.timestamp_millis()),
        Bson::Null => key.push_str("z;"),
        Bson::Document(document) => {
            key.push('{');
            for (name, value) in document {
                push_text(key, 'f', name);
                push_typed(key, value);
            }
            key.push('}');
        }
        Bson::Array(items) => {
            key.push('[');
            for item in items {
                push_typed(key, item);
            }
            key.push(']');
        }
        other => push_text(key, 'o', &format!("{other:?}")),
    }
}

#[cfg(test)]
mod tests {
    use bson::doc;
    use bson::oid::ObjectId;

    use super::*;

    #[test]
    fn the_same_filter_in_another_order_is_the_same_key() {
        let id = ObjectId::parse_str("608ea15e890e0c4d20101a4d").expect("an id");
        let first = query_key("one", &doc! { "apiPath": "test", "active": true, "user": id });
        let second = query_key("one", &doc! { "user": id, "active": true, "apiPath": "test" });
        assert_eq!(first, second);
    }

    #[test]
    fn values_of_different_types_are_different_keys() {
        let id = ObjectId::parse_str("608ea15e890e0c4d20101a4d").expect("an id");
        let keys = [
            query_key("one", &doc! { "a": "5" }),
            query_key("one", &doc! { "a": 5 }),
            query_key("one", &doc! { "a": 5.5 }),
            query_key("one", &doc! { "a": true }),
            query_key("one", &doc! { "a": "true" }),
            query_key("one", &doc! { "a": Bson::Null }),
            query_key("one", &doc! { "a": id }),
            query_key("one", &doc! { "a": "608ea15e890e0c4d20101a4d" }),
            query_key("one", &doc! { "a": { "$in": ["x", "y"] } }),
            query_key("one", &doc! { "a": { "$in": ["x"] }, "y": 1 }),
            query_key("one", &doc! { "a": ["x", "y"] }),
            query_key("one", &doc! { "a": "x", "b": "y" }),
            query_key("one", &doc! { "a": "xf1:bs1:y" }),
            query_key("one", &doc! { "a": "1:x", "b": "y" }),
            query_key("many", &doc! { "a": "5" }),
            query_key("one", &doc! {}),
        ];
        for (position, key) in keys.iter().enumerate() {
            for other in &keys[position + 1..] {
                assert_ne!(key, other);
            }
        }
    }

    #[test]
    fn a_key_says_each_type_and_length() {
        let id = ObjectId::parse_str("608ea15e890e0c4d20101a4d").expect("an id");
        let key = query_key(
            "one",
            &doc! {
                "f": "x", "a": 5, "b": true, "c": id, "d": bson::DateTime::from_millis(-7), "e": Bson::Null,
                "g": 1.5, "h": { "$in": [false, 2_i64] },
            },
        );
        assert_eq!(
            key,
            "onef1:an5;f1:bbtrue;f1:ci608ea15e890e0c4d20101a4d;f1:dd-7;f1:ez;f1:fs1:xf1:gn1.5;f1:h{f3:$in[bfalse;n2;]}"
        );
    }

    #[test]
    fn a_key_is_the_same_however_many_fields_its_filter_has() {
        // Up to a few fields are sorted where they stand, more of them in a list : the key is the same key.
        for count in [0_usize, 1, 2, 7, 8, 9, 20] {
            let mut filter = Document::new();
            let mut reversed = Document::new();
            for at in 0..count {
                filter.insert(format!("field{at:02}"), i32::try_from(at).expect("small"));
            }
            for at in (0..count).rev() {
                reversed.insert(format!("field{at:02}"), i32::try_from(at).expect("small"));
            }
            let key = query_key("one", &filter);
            assert_eq!(key, query_key("one", &reversed), "{count}");
            let mut expected = "one".to_owned();
            for at in 0..count {
                expected.push_str(&format!("f7:field{at:02}n{at};"));
            }
            assert_eq!(key, expected, "{count}");
            // Written at the end of what is there already.
            let mut after = "before ".to_owned();
            push_query_key(&mut after, "one", &filter);
            assert_eq!(after, format!("before {key}"));
        }
    }

    #[test]
    fn whole_numbers_are_one_key_whatever_their_width() {
        assert_eq!(query_key("one", &doc! { "a": 5_i32 }), query_key("one", &doc! { "a": 5_i64 }));
        assert_eq!(query_key("one", &doc! { "a": 5_i32 }), query_key("one", &doc! { "a": 5.0 }));
    }
}
