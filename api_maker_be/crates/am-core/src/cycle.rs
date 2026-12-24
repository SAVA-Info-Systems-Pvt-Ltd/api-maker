//! API calls which would call themselves for ever are refused.
//!
//! Code of an account can call APIs, whose hooks can call APIs again. Every call of one outer request carries its
//! request id, and each API notes itself under that id while it runs. An API which finds itself already noted is
//! being called from inside its own call : it answers with an error instead of going round again.

use bson::{Bson, doc};
use parking_lot::Mutex;

use crate::consts::status;
use crate::error::{Outcome, Thrown};

#[derive(Debug, Default)]
struct Entry {
    /// The API calls of the request, in the order they started.
    sequence: Vec<String>,
    /// The ones which are running.
    running: crate::FastSet<String>,
    /// How many HTTP requests hold the entry : calls made over HTTP carry the id of the request they come from.
    holders: u32,
}

/// How many parts the requests are kept in. Every request notes itself four times (it arrives, its API starts and
/// ends, it is answered) : with one lock for all of them, the threads which answer requests at the same time wait
/// for each other there, and spin while they wait. A request locks only the part its id falls into.
const PARTS: usize = 64;

/// The requests of one part, on a line of the cache of its own : two parts never share one.
#[derive(Debug, Default)]
#[repr(align(128))]
struct Part(Mutex<crate::FastMap<String, Entry>>);

/// The API calls of every request which is being answered.
#[derive(Debug)]
pub struct Cycles {
    parts: Box<[Part]>,
}

impl Default for Cycles {
    fn default() -> Self {
        Self { parts: (0..PARTS).map(|_| Part::default()).collect() }
    }
}

impl Cycles {
    /// The requests among which the one of this id is kept.
    fn part(&self, request_id: &str) -> &Mutex<crate::FastMap<String, Entry>> {
        use std::hash::BuildHasher as _;
        let hash = foldhash::fast::FixedState::default().hash_one(request_id);
        #[expect(clippy::cast_possible_truncation, reason = "only the low bits choose the part")]
        let at = hash as usize % PARTS;
        &self.parts[at].0
    }

    /// A request with this id arrived (`MetaHookOnRequest`).
    pub fn hold(&self, request_id: &str) {
        let mut requests = self.part(request_id).lock();
        match requests.get_mut(request_id) {
            Some(entry) => entry.holders += 1,
            None => {
                requests.insert(request_id.to_owned(), Entry { holders: 1, ..Entry::default() });
            }
        }
    }

    /// A request with this id was answered (`releaseCycleTracking`). The entry goes with its last holder : gives whether this
    /// was the one.
    pub fn release(&self, request_id: &str) -> bool {
        if request_id.is_empty() {
            return false;
        }
        let mut requests = self.part(request_id).lock();
        let Some(entry) = requests.get_mut(request_id) else { return false };
        if entry.holders > 1 {
            entry.holders -= 1;
            return false;
        }
        requests.remove(request_id);
        true
    }

    /// Whether a request with this id is being answered.
    #[must_use]
    pub fn is_held(&self, request_id: &str) -> bool {
        self.part(request_id).lock().get(request_id).is_some_and(|entry| entry.holders > 0)
    }

    /// Notes that the API named by `key` runs for the request, or refuses it when it is running already
    /// (`processCycleDetection`).
    ///
    /// # Errors
    ///
    /// An error for the client, with the sequence of the calls of the request.
    pub fn enter(&self, request_id: &str, key: &str) -> Outcome<()> {
        if request_id.is_empty() {
            return Ok(());
        }
        let mut requests = self.part(request_id).lock();
        // The request was held when it arrived, nearly always : its id is copied only for an entry which is new.
        if !requests.contains_key(request_id) {
            requests.insert(request_id.to_owned(), Entry::default());
        }
        let Some(entry) = requests.get_mut(request_id) else { return Ok(()) };
        entry.sequence.push(key.to_owned());
        if entry.running.insert(key.to_owned()) {
            return Ok(());
        }
        let sequence: Vec<Bson> = entry.sequence.iter().cloned().map(Bson::String).collect();
        Err(Thrown::Errors(vec![doc! {
            "code": status::INTERNAL_SERVER_ERROR,
            "message": format!("Duplicate API calls or cycle detected while calling api [{key}]."),
            "apiCallSequence": sequence,
        }]))
    }

    /// The API named by `key` is done for the request (`removeApiCallFromMap`).
    pub fn leave(&self, request_id: &str, key: &str) {
        let mut requests = self.part(request_id).lock();
        if let Some(entry) = requests.get_mut(request_id) {
            entry.running.remove(key);
            if let Some(position) = entry.sequence.iter().rposition(|item| item == key) {
                entry.sequence.remove(position);
            }
        }
    }

    /// Number of requests which are tracked.
    #[must_use]
    pub fn len(&self) -> usize {
        self.parts.iter().map(|part| part.0.lock().len()).sum()
    }

    /// `true` when no request is tracked.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The id the API calls of a request are tracked under. A call made by code is tracked apart from the request
/// which arrived, also when both carry the same request id : in the Node.js backend the calls of code are served
/// inside the sandbox the code runs in, which keeps a tracking of its own. So an API which is running for a
/// request is not known to the calls of its code, while those know each other.
#[must_use]
pub fn id_of<'a>(internals: &crate::request::Internals, request_id: &'a str) -> std::borrow::Cow<'a, str> {
    if internals.is_api_request_from_user == Some(false) && !request_id.is_empty() {
        std::borrow::Cow::Owned(format!("code {request_id}"))
    } else {
        std::borrow::Cow::Borrowed(request_id)
    }
}

/// The name an API of a table goes by in the tracking.
#[must_use]
pub fn instance_api_key(api_path: &str, instance: &str, database: &str, collection: &str, api_id: &str) -> String {
    format!("INSTANCES -> {api_path} -> {instance} -> {database} -> {collection} -> {api_id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_api_which_calls_itself_is_refused_with_the_sequence() {
        let cycles = Cycles::default();
        cycles.hold("r1");
        cycles.enter("r1", "a").expect("first call");
        cycles.enter("r1", "b").expect("another API");
        let Err(Thrown::Errors(errors)) = cycles.enter("r1", "a") else { panic!("refused") };
        assert_eq!(
            errors[0],
            doc! { "code": 500, "message": "Duplicate API calls or cycle detected while calling api [a].", "apiCallSequence": ["a", "b", "a"] }
        );
    }

    #[test]
    fn calls_of_code_are_tracked_apart_from_the_request_which_arrived() {
        use crate::request::Internals;

        let arrived = Internals::default();
        let of_code = Internals { is_api_request_from_user: Some(false), ..Internals::default() };
        assert_eq!(id_of(&arrived, "r1"), "r1");
        assert_eq!(id_of(&of_code, "r1"), "code r1");
        assert_eq!(id_of(&of_code, ""), "");

        // The API a request is for is not known to the calls its code makes, which know each other.
        let cycles = Cycles::default();
        cycles.enter(&id_of(&arrived, "r1"), "emit").expect("the request");
        cycles.enter(&id_of(&of_code, "r1"), "emit").expect("the first call of code");
        assert!(cycles.enter(&id_of(&of_code, "r1"), "emit").is_err());
    }

    #[test]
    fn an_api_can_run_again_once_it_is_done() {
        let cycles = Cycles::default();
        cycles.hold("r1");
        cycles.enter("r1", "a").expect("first call");
        cycles.leave("r1", "a");
        cycles.enter("r1", "a").expect("second call");
        // Another request is another story.
        cycles.enter("r2", "a").expect("another request");
    }

    #[test]
    fn the_entry_goes_with_its_last_holder() {
        let cycles = Cycles::default();
        cycles.hold("r1");
        cycles.hold("r1");
        assert!(!cycles.release("r1"), "another one holds it");
        assert_eq!(cycles.len(), 1);
        assert!(cycles.release("r1"), "the last one");
        assert!(cycles.is_empty());
        assert!(!cycles.release("r1") && !cycles.release(""), "nobody holds it");
        // An entry made by a call alone has one holder.
        cycles.enter("r3", "a").expect("call");
        assert!(cycles.release("r3"));
        assert!(cycles.is_empty());
    }

    #[test]
    fn a_request_is_held_while_it_is_answered() {
        let cycles = Cycles::default();
        assert!(!cycles.is_held("r1") && !cycles.is_held(""));
        cycles.hold("r1");
        cycles.hold("r1");
        cycles.enter("r1", "a").expect("call");
        assert!(cycles.is_held("r1") && !cycles.is_held("r2"));
        cycles.leave("r1", "a");
        cycles.release("r1");
        assert!(cycles.is_held("r1"), "by the other one");
        cycles.release("r1");
        assert!(!cycles.is_held("r1"));
        // (A call of code nobody holds is none which is answered.)
        cycles.enter("r1", "a").expect("call");
        assert!(!cycles.is_held("r1"));
    }

    #[test]
    fn keys_name_the_api() {
        assert_eq!(
            instance_api_key("test", "mongodb", "inventory", "customers", "SCHEMA_GET_BY_ID"),
            "INSTANCES -> test -> mongodb -> inventory -> customers -> SCHEMA_GET_BY_ID"
        );
    }
}
