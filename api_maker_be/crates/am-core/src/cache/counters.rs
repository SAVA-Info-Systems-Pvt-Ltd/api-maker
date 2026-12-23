//! How it is known that a kept answer is old : every change is counted, and an answer is one only while none of the counters
//! it falls under counted one since it was made, and none of the ones of the other tables it holds rows of.
//!
//! The changes of the tables of an instance are counted in one hash (`AM:temp:user:<account>:instance-api:<instance>:__changes`) :
//! one counter for the whole instance (the field with an empty name), one for each database (`<database>`) and one for each
//! table (`<database>:<table>`). The names are in small letters : a server may take `Orders` and `orders` for one table, and
//! where it does not, an answer is made anew once more than it had to be. A custom API and a system API have a hash each, with
//! a counter for all their answers.
//!
//! So what an answer falls under is read with one command, together with the answer. A counter is `<epoch> <changes>`, and
//! ` <id>=<changes>` for each answer whose own code made every change since that one ([`super::Making::id`]). The epoch says
//! when the counter was begun, by the clock of Redis, in which run of it, and which one it is (`<seconds>.<run>.<own>`) : one
//! which went (it expired, Redis was emptied) and came back is another one, and what was made before is no answer any more. So
//! is one of another run : a Redis which was started again holds what it held some time ago.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::collections::btree_map::{BTreeMap, Entry};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bson::Bson;

use super::scripts::Script;
use super::{Change, META, RESET, group_of, index_of};
use crate::FastMap;

/// What the key of a hash of counters ends with.
pub(super) const CHANGES: &str = ":__changes";
/// What the counter ends with which counts the calls of a custom API others name (`CA:name`, [`Change::Called`]). The kept
/// answers of these go with a call. The ones which are being made are kept : an answer is not compared with it meanwhile.
const CALLED: &str = "@called";
/// What the counter of a database ends with which counts every write of any table of it, once something asked for it : for an
/// answer of which nobody can say what tables it was made of. (No table has that name : [`as_part`].)
const ANY_TABLE: &str = "::any";
/// What the counter of a database ends with which counts what its tables are made of : their columns, their indexes.
const MADE: &str = "::made";
/// The field of a hash which says that counters were begun in it since it was read last ([`super::watches`]).
pub(super) const BEGUN: &str = "#";

/// A counter of changes : the key of the hash it is in, and its field there.
pub(crate) type Counter = (Arc<str>, Arc<str>);

/// How a counter was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Count {
    pub(super) counter: Counter,
    /// `<epoch> <changes>`.
    pub(super) was: String,
}

/// The hash of the counters of an instance, of a custom API or of a system API, from what the keys of its answers start with.
pub(super) fn hash_of(start: &str) -> Arc<str> {
    [start, CHANGES].concat().into()
}

/// What the keys of the answers of an instance start with, from the group of a table of it. `None` for the group of a custom
/// API or of a system API.
fn instance_of(group: &str) -> Option<&str> {
    let mut places = group.match_indices(':').map(|(at, _)| at);
    let (kind, instance) = (places.nth(3)?, places.nth(1)?);
    group[kind + 1..].starts_with("instance-api:").then(|| &group[..instance])
}

/// The schema a table is in when its name says none : `orders` and `public.orders` are one table.
const DEFAULT_SCHEMA: &str = "public.";

/// The one name of a table, for all the ones it goes by. (In a database where these are two tables, a write of one of them
/// counts for the other one too.)
pub(crate) fn one_name(table: &str) -> String {
    let table = in_small_letters(table.to_owned());
    match table.strip_prefix(DEFAULT_SCHEMA) {
        Some(short) => short.to_owned(),
        None => table,
    }
}

/// The field of the counter of a table.
pub(crate) fn field_of(database: &str, table: &str) -> String {
    // (In small letters after that : the key of an answer has the name as a part already.)
    format!("{}:{}", field_of_database(database), in_small_letters(as_part(&one_name(table)).into_owned()))
}

/// The field of the counter of a database.
fn field_of_database(database: &str) -> String {
    in_small_letters(as_part(database).into_owned())
}

/// (Most names are in small letters already.)
pub(crate) fn in_small_letters(name: String) -> String {
    if name.bytes().all(|byte| byte.is_ascii() && !byte.is_ascii_uppercase()) { name } else { name.to_lowercase() }
}

/// The counters the answer of a key falls under. `None` for a key which is no answer's.
pub(super) fn counters_of(key: &str) -> Option<Vec<Counter>> {
    let group = group_of(key)?;
    let Some(instance) = instance_of(group) else {
        let hash = hash_of(group);
        return Some(vec![(Arc::clone(&hash), Arc::default()), (hash, CALLED.into())]);
    };
    let (database, table) = group[instance.len() + 1..].split_once(':')?;
    Some(counters_in(&hash_of(instance), database, table))
}

/// The counters of everything, of a database and of a table, in a hash.
fn counters_in(hash: &Arc<str>, database: &str, table: &str) -> Vec<Counter> {
    in_hash(hash, [String::new(), field_of_database(database), field_of(database, table)])
}

/// The counters of these fields, in a hash.
fn in_hash(hash: &Arc<str>, fields: [String; 3]) -> Vec<Counter> {
    fields.map(|field| (Arc::clone(hash), field.into())).into()
}

/// Whether a counter counts calls ([`CALLED`]). (A table can have a name which ends so : its counter counts writes.)
pub(super) fn counts_calls(counter: &Counter) -> bool {
    counter.1.ends_with(CALLED) && counter.0.split(':').nth(4) != Some("instance-api")
}

/// What a counter was, from what Redis holds of it : `<epoch> <changes>`, without the answers which made them.
pub(super) fn count_of(counter: &str) -> Option<&str> {
    let epoch = counter.find(' ')?;
    let changes = counter[epoch + 1..].find(' ').map_or(counter.len(), |end| epoch + 1 + end);
    Some(&counter[..changes])
}

/// When a counter was begun, in seconds by the clock of Redis.
pub(super) fn begun_at(counter: &str) -> Option<u64> {
    counter.split('.').next()?.parse().ok()
}

/// Whether a counter was begun in a run of Redis.
fn is_of_the_run(counter: &str, run: &str) -> bool {
    let of = counter.split_once('.').and_then(|(_, rest)| rest.strip_prefix(run));
    of.is_some_and(|rest| rest.starts_with('.'))
}

/// The first of two counts of a counter. `None` when it was begun anew between them : nobody knows what changed meanwhile.
fn first_of<'a>(one: &'a str, other: &'a str) -> Option<&'a str> {
    let ((epoch, changes), (other_epoch, other_changes)) = (one.split_once(' ')?, other.split_once(' ')?);
    let (changes, other_changes) = (changes.parse::<u64>().ok()?, other_changes.parse::<u64>().ok()?);
    (epoch == other_epoch).then_some(if changes <= other_changes { one } else { other })
}

/// Counters which are asked of Redis together, each hash with one command.
#[derive(Debug, Default)]
pub(super) struct Asked<'a> {
    pub(super) hashes: Vec<(&'a str, Vec<&'a str>)>,
}

impl<'a> Asked<'a> {
    pub(super) fn of(counters: impl IntoIterator<Item = &'a Counter>) -> Self {
        let mut hashes: Vec<(&str, Vec<&str>)> = Vec::new();
        for (hash, field) in counters {
            let (hash, field) = (&**hash, &**field);
            let at = hashes.iter().position(|(known, _)| *known == hash).unwrap_or_else(|| {
                hashes.push((hash, Vec::with_capacity(4)));
                hashes.len() - 1
            });
            if !hashes[at].1.contains(&field) {
                hashes[at].1.push(field);
            }
        }
        Self { hashes }
    }

    pub(super) fn read(&self, read: &mut redis::Pipeline) {
        for (hash, fields) in &self.hashes {
            read.cmd("HMGET").arg(hash).arg(fields);
        }
    }

    /// The counters, from what this run of Redis said to each command of [`Self::read`]. The ones of another run are none.
    pub(super) fn said(&self, said: Vec<Vec<Option<String>>>, run: &str) -> Counters<'a> {
        let asked = self.hashes.iter().flat_map(|(hash, fields)| fields.iter().map(move |field| (*hash, *field)));
        let counters = asked.zip(said.into_iter().flatten().map(|said| said.filter(|said| is_of_the_run(said, run))));
        Counters(counters.map(|((hash, field), said)| (hash, field, said)).collect())
    }
}

/// How counters are. (There are few of them : the ones of an answer.)
#[derive(Debug, Default)]
pub(super) struct Counters<'a>(Vec<(&'a str, &'a str, Option<String>)>);

impl Counters<'_> {
    /// `<epoch> <changes>` of a counter. `None` when nobody asked for it in a while.
    pub(super) fn get(&self, (hash, field): &Counter) -> Option<&str> {
        let found = self.0.iter().find(|(of, name, _)| **name == **field && **of == **hash)?;
        count_of(found.2.as_deref()?)
    }

    /// Whether a counter was asked for with these.
    pub(super) fn holds(&self, (hash, field): &Counter) -> bool {
        self.0.iter().any(|(of, name, _)| **name == **field && **of == **hash)
    }

    /// How these are. `None` when one of them is not there.
    pub(super) fn all(&self, counters: &[Counter]) -> Option<Vec<Count>> {
        let count = |counter: &Counter| Some(Count { counter: counter.clone(), was: self.get(counter)?.to_owned() });
        counters.iter().map(count).collect()
    }
}

/// The tables an answer is made of besides its own, how often each of them was changed when nothing was read of it yet.
/// They are read by calls API Maker makes for the answer ([`crate::request::Internals::made_of`]) : each notes its table
/// here, before it reads. The ones the database reads by itself are noted by who asks it to ([`super::noted_with`]).
#[derive(Debug)]
pub struct MadeOf {
    /// `None` once one of the counters is not known : the answer is not kept.
    counts: parking_lot::Mutex<Option<BTreeMap<Counter, String>>>,
    /// Counters which were read with the look for the answer, before anything was read for it : the ones the last answers
    /// like it were made of. Who notes one of them asks nobody.
    known: parking_lot::Mutex<FastMap<Counter, String>>,
    /// The same of the answer this one is a part of : what is noted here is noted there too.
    above: Option<Arc<MadeOf>>,
    /// Code runs for the answer : a change of what it is made of can be its own ([`Change::Written`]).
    is_helped: AtomicBool,
}

impl MadeOf {
    pub(crate) fn under(above: Option<&Arc<Self>>) -> Arc<Self> {
        Self::knowing(above, FastMap::default())
    }

    pub(super) fn knowing(above: Option<&Arc<Self>>, known: FastMap<Counter, String>) -> Arc<Self> {
        Arc::new(Self {
            counts: parking_lot::Mutex::new(Some(BTreeMap::new())),
            known: parking_lot::Mutex::new(known),
            above: above.cloned(),
            is_helped: AtomicBool::new(false),
        })
    }

    /// Notes how counters are, before what they count is read.
    pub(super) fn note(&self, counts: &[Count]) {
        let mut noted = self.counts.lock();
        for Count { counter, was } in counts {
            let known = noted.as_mut().is_none_or(|known| match known.entry(counter.clone()) {
                Entry::Vacant(place) => {
                    place.insert(was.clone());
                    true
                }
                // Read more than once : the answer can hold the rows of the first time.
                Entry::Occupied(mut place) => match first_of(place.get(), was).map(str::to_owned) {
                    Some(first) => {
                        place.insert(first);
                        true
                    }
                    None => false,
                },
            });
            if !known {
                *noted = None;
            }
        }
        drop(noted);
        if let Some(above) = &self.above {
            above.note(counts);
        }
    }

    /// Notes that nobody knows what changes from now on.
    pub(crate) fn note_unknown(&self) {
        *self.counts.lock() = None;
        if let Some(above) = &self.above {
            above.note_unknown();
        }
    }

    /// Notes that code runs for the answer from now on.
    pub(super) fn note_help(&self) {
        self.is_helped.store(true, Ordering::Release);
        if let Some(above) = &self.above {
            above.note_help();
        }
    }

    /// Whether code ran for the answer.
    pub(super) fn is_helped(&self) -> bool {
        self.is_helped.load(Ordering::Acquire)
    }

    /// Whether there is nothing to ask of these counters any more : they are noted, or the answer is not kept anyway.
    pub(super) fn is_settled(&self, counters: &[Counter]) -> bool {
        self.counts.lock().as_ref().is_none_or(|known| counters.iter().all(|counter| known.contains_key(counter)))
    }

    /// How these counters were when the look for this answer, or for one it is a part of, was made. `None` when one of them
    /// was not read then.
    pub(super) fn known(&self, counters: &[Counter]) -> Option<Vec<Count>> {
        let known = self.known.lock();
        let count = |counter: &Counter| Some(Count { counter: counter.clone(), was: known.get(counter)?.clone() });
        let found: Option<Vec<Count>> = counters.iter().map(count).collect();
        drop(known);
        found.or_else(|| self.above.as_ref()?.known(counters))
    }

    /// The counters, but the ones the answer falls under itself (`own`) : these were looked at first. `None` when one is not
    /// known.
    pub(super) fn besides(&self, own: &[Count]) -> Option<Vec<Count>> {
        let noted = self.counts.lock();
        let counts = noted.as_ref()?.iter().filter(|(counter, _)| !own.iter().any(|own| own.counter == **counter));
        Some(counts.map(|(counter, was)| Count { counter: counter.clone(), was: was.clone() }).collect())
    }

    /// What is noted, for the process which makes the answer the rows were read for here ([`Self::note_elsewhere`]) : a list of
    /// `[hash, field, count, field, count…]`. `null` when one of the counters is not known.
    #[must_use]
    pub fn noted(&self) -> Bson {
        match self.counts.lock().as_ref() {
            Some(noted) => said_of(noted.iter()),
            None => Bson::Null,
        }
    }

    /// Notes what another process noted ([`Self::noted`]). Anything else says that nobody knows.
    pub(crate) fn note_elsewhere(&self, noted: &Bson) {
        match counts_of(noted) {
            Some(counts) => self.note(&counts),
            None => self.note_unknown(),
        }
    }

    /// The counters this process knows how they were before anything was read for the answer, for another one which reads
    /// rows for it ([`Self::for_another`]) : it asks nobody for these.
    pub(crate) fn told(&self) -> Bson {
        let mut told = BTreeMap::new();
        let mut of = Some(self);
        while let Some(made_of) = of {
            for (counter, was) in made_of.known.lock().iter() {
                told.entry(counter.clone()).or_insert_with(|| was.clone());
            }
            // (What was noted already was read before, too.)
            if let Some(noted) = made_of.counts.lock().as_ref() {
                told.extend(noted.iter().map(|(counter, was)| (counter.clone(), was.clone())));
            }
            of = made_of.above.as_deref();
        }
        said_of(told.iter())
    }

    /// Where the tables are noted whose rows are read here for an answer another process makes : `told` is what that one
    /// knows ([`Self::told`]). `None` when it makes none which is to be kept.
    #[must_use]
    pub fn for_another(told: Option<&Bson>) -> Option<Arc<Self>> {
        let known = counts_of(told?)?.into_iter().map(|count| (count.counter, count.was)).collect();
        Some(Self::knowing(None, known))
    }
}

/// Counters and how they are, as one process says them to another : `[hash, field, count, field, count…]` for each hash.
fn said_of<'a>(counts: impl Iterator<Item = (&'a Counter, &'a String)>) -> Bson {
    let mut hashes: Vec<Vec<Bson>> = Vec::new();
    for ((hash, field), was) in counts {
        // (They are in the order of their hashes.)
        if hashes.last().and_then(|last| last.first()?.as_str()) != Some(hash) {
            hashes.push(vec![Bson::from(&**hash)]);
        }
        if let Some(last) = hashes.last_mut() {
            last.extend([Bson::from(&**field), Bson::from(was.as_str())]);
        }
    }
    hashes.into()
}

/// What another process said with [`said_of`]. `None` when it can not be read.
fn counts_of(said: &Bson) -> Option<Vec<Count>> {
    let mut counts = Vec::new();
    for of_hash in said.as_array()? {
        let (hash, fields) = of_hash.as_array()?.split_first()?;
        let hash: Arc<str> = hash.as_str()?.into();
        let (pairs, []) = fields.as_chunks::<2>() else { return None };
        for [field, was] in pairs {
            let counter = (Arc::clone(&hash), field.as_str()?.into());
            counts.push(Count { counter, was: was.as_str()?.to_owned() });
        }
    }
    Some(counts)
}

/// What a change makes old : the counters it counts for, and the kept answers which are dropped with it. (An answer is none
/// any more once its counter counted. It is dropped so that Redis holds no answer nobody is given.)
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Stale {
    pub(super) counters: BTreeSet<Counter>,
    /// Every counter of a hash whose field starts so : a table whose name nobody knows, of a schema somebody does.
    pub(super) starting: BTreeSet<Counter>,
    /// Every counter of a hash whose field ends so : a table of any database, of any schema.
    pub(super) ending: BTreeSet<Counter>,
    /// The groups whose answers are dropped.
    groups: BTreeSet<String>,
    /// Hashes whose counters are all begun anew.
    hashes: BTreeSet<String>,
    /// Every counter is begun anew : nobody could go through the keys of Redis to find the ones which are meant.
    is_everything: bool,
}

/// Where tables are, as the keys of their answers name it : an instance of an account.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Place {
    /// The hash of the counters of what is there : `AM:temp:user:<account>:instance-api:<instance>:__changes`.
    hash: Arc<str>,
}

impl Place {
    pub(crate) fn new(account: &str, instance: &str) -> Self {
        let parts = ["AM:temp:user", account, "instance-api", &as_part(instance)];
        Self { hash: hash_of(&parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(":")) }
    }

    /// Its instance, as the keys name it.
    pub(crate) fn instance(&self) -> &str {
        &self.hash[..self.hash.len() - CHANGES.len()]
    }

    /// What the keys of the answers of a table start with.
    pub(crate) fn key(&self, database: &str, table: &str) -> String {
        let parts = [self.instance(), &*as_part(database), &*as_part(table)];
        parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(":")
    }

    /// The hash of the counters of what is there.
    pub(super) fn hash(&self) -> &Arc<str> {
        &self.hash
    }

    /// The counters an answer falls under which holds rows of a table. `database` is the one the table is in, whatever name it is
    /// asked by.
    pub(crate) fn counters(&self, database: &str, table: &str) -> Vec<Counter> {
        counters_in(&self.hash, database, table)
    }

    /// The counters an answer falls under of which nobody can say what tables of a database it was made of. (Without a
    /// database : of any one of the server.)
    pub(crate) fn any_table(&self, database: &str) -> Vec<Counter> {
        self.of_database(database, ANY_TABLE)
    }

    /// The counters an answer falls under which says what the tables of a database are made of.
    pub(crate) fn made(&self, database: &str) -> Vec<Counter> {
        self.of_database(database, MADE)
    }

    /// The counters of everything, of a database, and the one of something of it.
    fn of_database(&self, database: &str, end: &str) -> Vec<Counter> {
        let database = field_of_database(database);
        in_hash(&self.hash, [String::new(), database.clone(), database + end])
    }
}

/// A name as a key holds it : a `:` tells the parts of a key apart, so none is in a name.
fn as_part(name: &str) -> Cow<'_, str> {
    if name.contains(':') { Cow::Owned(name.replace(':', "%3A")) } else { Cow::Borrowed(name) }
}

impl Stale {
    /// The answers whose keys start with this : the ones of a table, of a custom API or of a system API. Whether it is one of
    /// these.
    pub(crate) fn group(&mut self, start: &str) -> bool {
        // (The key of an answer nobody keeps.)
        let key = format!("{start}:-");
        let Some(counter) = counters_of(&key).into_iter().flatten().rfind(|counter| !counts_calls(counter)) else {
            return false;
        };
        self.counters.insert(counter);
        self.groups.insert(start.to_owned());
        true
    }

    /// A table : the answers of it, and the ones which hold rows of it.
    pub(crate) fn table(&mut self, place: &Place, database: &str, table: &str) {
        self.counters.insert((Arc::clone(place.hash()), field_of(database, table).into()));
    }

    /// The answers of a table are dropped too : some are kept of it.
    pub(crate) fn answers_of(&mut self, place: &Place, database: &str, table: &str) {
        self.table(place, database, table);
        self.groups.insert(place.key(database, table));
    }

    /// The tables of a database whose names start so.
    pub(crate) fn tables_starting(&mut self, place: &Place, database: &str, start: &str) {
        let start = in_small_letters(start.to_owned());
        if DEFAULT_SCHEMA.starts_with(&start) {
            // (Whatever is in that schema goes by a name which does not start so.)
            return self.database(place, database);
        }
        self.starting.insert((Arc::clone(place.hash()), field_of(database, &start).into()));
    }

    /// Every table of a database.
    pub(crate) fn database(&mut self, place: &Place, database: &str) {
        self.counters.insert((Arc::clone(place.hash()), field_of_database(database).into()));
    }

    /// Every table of an instance.
    pub(crate) fn instance(&mut self, place: &Place) {
        self.counters.insert((Arc::clone(place.hash()), Arc::default()));
    }

    /// The answers of which nobody can say what tables of a database they were made of ([`Place::any_table`]).
    pub(crate) fn any_table(&mut self, place: &Place, database: &str) {
        self.of_database(place, database, ANY_TABLE);
    }

    /// What the tables of a database are made of ([`Place::made`]).
    pub(crate) fn made(&mut self, place: &Place, database: &str) {
        self.of_database(place, database, MADE);
    }

    /// Something of a database, and of any database of its server : for an answer of which nobody can say even that.
    fn of_database(&mut self, place: &Place, database: &str, end: &str) {
        self.counters.insert((Arc::clone(place.hash()), (field_of_database(database) + end).into()));
        self.counters.insert((Arc::clone(place.hash()), end.into()));
    }

    /// The counters every answer falls under whose key matches a pattern of more than a group. Whether there are any : an
    /// instance has a hash of its own, and what matches a pattern of more than that is met when its keys are looked for.
    pub(super) fn wide(&mut self, pattern: &str) -> bool {
        let start = &pattern[..pattern.find(['*', '?', '[', '\\']).unwrap_or(pattern.len())];
        let Some(start) = start.rfind(':').map(|end| &start[..end]) else { return false };
        // (The group of a table of the instance, or of its database.)
        let of_start = format!("{start}:-");
        let Some(instance) = instance_of(&of_start).filter(|instance| instance.len() <= start.len()) else {
            return false;
        };
        let (hash, rest) = (hash_of(instance), &pattern[start.len() + 1..]);
        // (A table of any name which ends so, of any database.)
        let any = rest.strip_prefix("*:*").and_then(|rest| rest.strip_suffix(":*"));
        if let Some(table) = any.filter(|table| !table.is_empty() && !table.contains(['*', '?', '[', '\\'])) {
            self.ending.insert((hash, in_small_letters(table.to_owned()).into()));
            return true;
        }
        let database = start.get(instance.len() + 1..).filter(|_| rest == "*").unwrap_or_default();
        self.counters.insert((hash, in_small_letters(database.to_owned()).into()));
        true
    }

    /// Whatever is kept.
    pub(super) fn everything(&mut self) {
        self.is_everything = true;
    }

    pub(super) fn is_everything(&self) -> bool {
        self.is_everything
    }

    /// Whether it counts for counters nobody can name here.
    pub(super) fn is_of_more_than_counters(&self) -> bool {
        self.is_everything || !(self.starting.is_empty() && self.ending.is_empty() && self.hashes.is_empty())
    }

    /// A hash whose counters are all begun anew.
    pub(super) fn hash(&mut self, hash: String) {
        self.hashes.insert(hash);
    }

    pub(crate) fn extend(&mut self, other: Self) {
        self.counters.extend(other.counters);
        self.starting.extend(other.starting);
        self.ending.extend(other.ending);
        self.groups.extend(other.groups);
        self.hashes.extend(other.hashes);
        self.is_everything |= other.is_everything;
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.len() == 0 && !self.is_everything
    }

    /// How many counters and groups these are.
    pub(super) fn len(&self) -> usize {
        self.counters.len() + self.starting.len() + self.ending.len() + self.groups.len() + self.hashes.len()
    }

    /// Whether it counts for something of a place.
    #[cfg(test)]
    pub(crate) fn counts(&self, place: &Place) -> bool {
        self.hashes().contains(&**place.hash())
    }

    /// The hashes of the counters.
    pub(super) fn hashes(&self) -> BTreeSet<&str> {
        self.counters.iter().chain(&self.starting).chain(&self.ending).map(|(hash, _)| &**hash).collect()
    }

    /// The command which counts the change and drops the answers, in one step ([`DROP`]).
    pub(super) fn command(&self, change: Change<'_>, forget_after: u64) -> redis::Cmd {
        fn place<'a>(keys: &mut Vec<Cow<'a, str>>, key: Cow<'a, str>) -> usize {
            keys.iter().position(|known| *known == key).unwrap_or_else(|| {
                keys.push(key);
                keys.len() - 1
            }) + 1
        }
        let mut keys: Vec<Cow<'_, str>> = Vec::new();
        let mut steps: Vec<(&str, usize, &str)> = Vec::new();
        for (step, counters) in [("c", &self.counters), ("s", &self.starting), ("e", &self.ending)] {
            for (hash, text) in counters {
                steps.push((step, place(&mut keys, Cow::Borrowed(hash)), text));
            }
        }
        for group in &self.groups {
            steps.push(("d", place(&mut keys, Cow::Owned(index_of(group))), ""));
        }
        for hash in &self.hashes {
            steps.push(("h", place(&mut keys, Cow::Borrowed(hash)), ""));
        }
        let (spared, called) = match change {
            Change::Written(ids) => (ids.unwrap_or_default(), ""),
            Change::Called => ("", CALLED),
        };
        let room = keys.iter().map(|key| key.len()).chain(steps.iter().map(|(.., text)| text.len() + 4)).sum::<usize>();
        let mut command = DROP.command_of(5 + keys.len() + 3 * steps.len(), room + spared.len() + 32);
        command.arg(keys.len());
        for key in &keys {
            command.arg(&**key);
        }
        command.arg(META).arg(spared).arg(called).arg(forget_after);
        for (step, place, text) in steps {
            command.arg(step).arg(place).arg(text);
        }
        command
    }
}

/// Counts a change and drops the kept answers it makes old, in one step (`KEYS` : hashes of counters and indexes of groups of
/// answers). `ARGV` : what the keys of the facts of an answer end with, the ids of the answers whose own code made the change,
/// what the names of the counters of calls end with when it is one, after how many seconds a counter is forgotten, then three for
/// each step, its kind, the place of its key and its text :
///  - `c` counts for the counter of that name. One nobody asked for has no answer which is being made, and is in none.
///  - `s` counts for every counter whose name starts so, `e` for every one whose name ends so.
///  - `d` drops the answers an index names, and the index with them.
///  - `h` forgets every counter of a hash.
///
/// A counter which was begun long ago is forgotten instead : what is made of it is as old as if it counted, and who writes a
/// table nobody asks for any more has nothing to tell from then on. So is one which can not be written, because the memory of
/// Redis is full : nothing is an answer then which falls under it. Gives how many keys of answers were found.
pub(super) static DROP: Script = Script::of(
    r"
        local facts, spared, called, forget_after = ARGV[1], ARGV[2], ARGV[3], tonumber(ARGV[4])
        if redis.replicate_commands then
            redis.replicate_commands()
        end
        local call, now = redis.call, nil
        local function set(key, field, value)
            local said = redis.pcall('HSET', key, field, value)
            if type(said) == 'table' and said.err then
                call('HDEL', key, field)
            end
        end
        local function count(key, field)
            local counter = call('HGET', key, field)
            if not counter then
                return
            end
            local begun, epoch, changes, own = string.match(counter, '^(%d+)(%S+) (%d+)(.*)$')
            now = now or tonumber(call('TIME')[1])
            if not begun or (spared == '' and now - begun > forget_after) then
                call('HDEL', key, field)
                set(key, '#', now .. '-' .. field)
                return
            end
            local alone = ''
            if spared ~= '' then
                local since = {}
                for id, from in string.gmatch(own, '(%w+)=(%d+)') do
                    since[id] = from
                end
                for id in string.gmatch(spared, '%w+') do
                    alone = alone .. ' ' .. id .. '=' .. (since[id] or changes)
                end
            end
            set(key, field, begun .. epoch .. ' ' .. string.format('%d', changes + 1) .. alone)
        end
        local found = 0
        for at = 5, #ARGV, 3 do
            local step, key, text = ARGV[at], KEYS[tonumber(ARGV[at + 1])], ARGV[at + 2]
            if step == 'c' then
                count(key, text .. called)
            elseif step == 's' or step == 'e' then
                for _, field in ipairs(call('HKEYS', key)) do
                    local part = step == 's' and string.sub(field, 1, #text) or string.sub(field, -#text)
                    if part == text then
                        count(key, field)
                    end
                end
            elseif step == 'h' then
                call('DEL', key)
            else
                local answers = call('SMEMBERS', key)
                for _, answer in ipairs(answers) do
                    found = found + call('DEL', answer, answer .. facts)
                end
                if #answers > 0 then
                    call('DEL', key)
                end
            end
        end
        return found
        ",
);

/// Begins the counters nobody asked for in a while, and gives how all of them are (`KEYS` : their hashes ; `ARGV` : how many
/// seconds a hash is known, what tells the new counters from any other (`<run>.<own>`), the most counters of a hash, then the
/// place of its hash and the field of each). One of another run of Redis is begun anew. A hash of too many counters is begun
/// anew : whoever asks for tables which are not there makes no hash without end.
pub(super) static BEGIN: Script = Script::of(
    r"
        local known, own, most = ARGV[1], ARGV[2], tonumber(ARGV[3])
        if redis.replicate_commands then
            redis.replicate_commands()
        end
        local epoch, run = redis.call('TIME')[1] .. '.' .. own, string.match(own, '^[^.]*%.')
        for _, key in ipairs(KEYS) do
            if redis.call('HLEN', key) > most then
                redis.call('DEL', key)
            end
        end
        local counters = {}
        for at = 4, #ARGV, 2 do
            local key, field = KEYS[tonumber(ARGV[at])], ARGV[at + 1]
            local counter = redis.call('HGET', key, field)
            if not counter or string.match(counter, '^%d+%.([^. ]*%.)') ~= run then
                counter = epoch .. ' 0'
                redis.call('HSET', key, field, counter)
                redis.call('HSET', key, '#', own)
            end
            counters[#counters + 1] = counter
        end
        for _, key in ipairs(KEYS) do
            redis.call('EXPIRE', key, known)
        end
        return counters
        ",
);

/// An answer on its way to Redis.
pub(super) struct ToKeep<'a> {
    pub(super) key: &'a str,
    pub(super) body: &'a str,
    /// What is known of it, with how the counters were it goes by.
    pub(super) facts: &'a str,
    /// The key of the index of its group.
    pub(super) index: &'a str,
    /// How the counters were it falls under when nothing was read for it yet.
    pub(super) own: &'a [Count],
    /// The same of the ones of the other tables it is made of.
    pub(super) others: &'a [Count],
    /// How long it is kept, and how long its counters are known, in seconds.
    pub(super) seconds: u64,
    pub(super) known: u64,
}

impl ToKeep<'_> {
    /// The commands which keep it, in one step. Whether something changed since it began is not looked at : its facts say how
    /// its counters were then, and it is an answer only while they are so.
    pub(super) fn commands(&self) -> redis::Pipeline {
        let mut keep = redis::Pipeline::with_capacity(8);
        keep.atomic();
        for (key, text) in [(self.key, self.body), (&[self.key, META].concat(), self.facts)] {
            let mut set = redis::Cmd::with_capacity(5, key.len() + text.len() + 16);
            set.arg("SET").arg(key).arg(text).arg("EX").arg(self.seconds);
            keep.add_command(set).ignore();
        }
        // The key goes in the index with it, which lasts as long as the last answer it names.
        keep.cmd("SADD").arg(self.index).arg(self.key).ignore();
        keep.cmd("EXPIRE").arg(self.index).arg(self.seconds).ignore();
        for hash in self.by_hash().map(|counts| &counts[0].counter.0).collect::<BTreeSet<_>>() {
            keep.cmd("EXPIRE").arg(&**hash).arg(self.known).ignore();
        }
        keep
    }

    /// The command which keeps it when nothing changed since it began but what its own code changed ([`KEEP`]). `id` : what
    /// that code goes by. `mark` : the one of the last request which wanted it anew, as it was when it began.
    pub(super) fn command(&self, id: &str, mark: &str) -> redis::Cmd {
        let groups: Vec<&[Count]> = self.by_hash().flat_map(|counts| counts.chunks(MOST_AT_ONCE)).collect();
        let counts = self.own.len() + self.others.len();
        let room = self.body.len() + self.facts.len() + (4 + groups.len() + counts) * (self.key.len() + 16);
        let mut keep = KEEP.command_of(12 + 2 * groups.len() + 2 * counts, room);
        keep.arg(4 + groups.len()).arg(self.key).arg([self.key, META].concat()).arg(self.index);
        keep.arg([self.key, RESET].concat());
        for counts in &groups {
            keep.arg(&*counts[0].counter.0);
        }
        let own = self.own.iter().map(|count| if counts_calls(&count.counter) { 'c' } else { 'w' });
        let kinds: String = own.chain(self.others.iter().map(|_| 'o')).collect();
        keep.arg(self.body).arg(self.facts).arg(self.seconds).arg(self.known).arg(id).arg(mark).arg(kinds);
        for counts in groups {
            keep.arg(counts.len());
            for count in counts {
                keep.arg(&*count.counter.1);
            }
            for count in counts {
                keep.arg(&count.was);
            }
        }
        keep
    }

    /// The counters, its own ones first, in the order its facts name them : the ones of a hash which come one after the other
    /// together.
    fn by_hash(&self) -> impl Iterator<Item = &[Count]> {
        by_hash(self.own).chain(by_hash(self.others))
    }
}

/// The ones of counters which come one after the other and are of one hash, together.
pub(super) fn by_hash(counts: &[Count]) -> impl Iterator<Item = &[Count]> {
    counts.chunk_by(|one, next| one.counter.0 == next.counter.0)
}

/// How many counters a script reads with one command.
const MOST_AT_ONCE: usize = 1_000;

/// Keeps an answer (`KEYS` : its text, its facts, the index of its group, the mark of who wanted it anew, then the hashes of
/// the counters) when nothing changed since it was looked for : each counter is of the same epoch and counted no change since,
/// or only changes of the code of the answer itself, and nobody wanted the answer anew.
///
/// `ARGV` : the text, the facts, for how many seconds it is kept and its counters are known, the id of the answer, the mark as
/// it was, and a letter for each counter : `w` for one the answer falls under, `c` for one of these which counts calls and may
/// have counted some, `o` for one of another table it is made of. Then for each hash how many counters are read of it, their
/// fields, and how they were.
///
/// Its facts say how the counters are which it falls under (`own`) and the ones of the other tables (`counts`, in the order the
/// facts name them), at their end. When one of them counted since, they say how it is now. Gives whether it was kept.
pub(super) static KEEP: Script = Script::of(
    r#"
        local call, counters, is_another, at = redis.call, {}, false, 8
        for place = 5, #KEYS do
            local many = tonumber(ARGV[at])
            local read = call('HMGET', KEYS[place], unpack(ARGV, at + 1, at + many))
            for number = 1, many do
                local counter, was = read[number], ARGV[at + many + number]
                if counter ~= was then
                    local epoch, changes, by = string.match(counter or '', '^(%S+) (%d+)(.*)$')
                    local seen_epoch, seen = string.match(was, '^(%S+) (%d+)$')
                    if not epoch or epoch ~= seen_epoch then
                        return 0
                    end
                    if changes ~= seen and string.sub(ARGV[7], #counters + 1, #counters + 1) ~= 'c' then
                        local since = string.match(by, ' ' .. ARGV[5] .. '=(%d+)')
                        if not since or tonumber(since) > tonumber(seen) then
                            return 0
                        end
                    end
                    counter, is_another = epoch .. ' ' .. changes, true
                end
                counters[#counters + 1] = counter
            end
            at = at + 2 * many + 1
        end
        if (call('GET', KEYS[4]) or '') ~= ARGV[6] then
            return 0
        end
        local facts, seconds = ARGV[2], ARGV[3]
        if is_another then
            local own, others = {}, {}
            for number, counter in ipairs(counters) do
                local of = string.sub(ARGV[7], number, number) == 'o' and others or own
                of[#of + 1] = '"' .. counter .. '"'
            end
            facts = string.sub(facts, 1, string.find(facts, ',"own":[', 1, true) - 1)
            facts = facts .. ',"own":[' .. table.concat(own, ',') .. ']'
            if #others > 0 then
                facts = facts .. ',"counts":[' .. table.concat(others, ',') .. ']'
            end
            facts = facts .. '}'
        end
        call('SET', KEYS[1], ARGV[1], 'EX', seconds)
        call('SET', KEYS[2], facts, 'EX', seconds)
        call('SADD', KEYS[3], KEYS[1])
        call('EXPIRE', KEYS[3], seconds)
        for place = 5, #KEYS do
            call('EXPIRE', KEYS[place], ARGV[4])
        end
        return 1
        "#,
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_has_one_counter_whatever_it_is_called() {
        for (name, one) in [
            ("orders", "orders"),
            ("Orders", "orders"),
            ("public.orders", "orders"),
            ("Public.Orders", "orders"),
            ("crm.orders", "crm.orders"),
            // (No schema of these names : these are other tables.)
            ("publications.orders", "publications.orders"),
            ("mypublic.orders", "mypublic.orders"),
            ("BESTÄTIGT", "bestätigt"),
            ("", ""),
        ] {
            assert_eq!(one_name(name), one, "{name}");
        }
        assert_eq!(field_of("Shop", "public.Orders"), "shop:orders");
        // A name with what tells the parts of a field apart.
        assert_eq!(field_of("sh:op", "or:ders"), "sh%3aop:or%3aders");
        assert_ne!(field_of("a:b", "c"), field_of("a", "b:c"));
    }

    #[test]
    fn a_place_says_which_instance_it_is() {
        for (instance, named) in [
            ("shop", "AM:temp:user:6b2b:instance-api:shop"),
            ("sh:op", "AM:temp:user:6b2b:instance-api:sh%3Aop"),
            ("", "AM:temp:user:6b2b:instance-api"),
            ("Läden", "AM:temp:user:6b2b:instance-api:Läden"),
        ] {
            let place = Place::new("6b2b", instance);
            assert_eq!((place.instance(), &**place.hash()), (named, &*format!("{named}{CHANGES}")), "{instance}");
            let counters = place.counters("main", "orders");
            assert!(counters.iter().all(|(hash, _)| hash == place.hash()), "{instance} : {counters:?}");
        }
        assert_eq!(Place::new("6b2b", "sh:op").key("Main", "x:y"), "AM:temp:user:6b2b:instance-api:sh%3Aop:Main:x%3Ay");
    }

    #[test]
    fn an_answer_and_a_write_of_its_table_have_a_counter_in_common() {
        let account = "6b2b";
        let place = Place::new(account, "sh:op");
        for (database, table, written) in [
            ("Main", "public.Orders", "orders"),
            ("Main", "public.Orders", "PUBLIC.orders"),
            ("ma:in", "or:ders", "Or:ders"),
            ("main", "crm.orders", "CRM.Orders"),
        ] {
            let key = format!("{}:0f", place.key(database, table));
            let of_key = counters_of(&key).expect("an answer of a table");
            assert_eq!(of_key, place.counters(database, table), "{key}");
            let mut stale = Stale::default();
            stale.table(&place, &database.to_uppercase(), written);
            assert!(stale.counters.iter().all(|counter| of_key.contains(counter)), "{key} : {stale:?}");
            let mut other = Stale::default();
            other.table(&place, database, "order");
            other.table(&place, "mai", table);
            other.table(&Place::new(account, "shop"), database, table);
            other.table(&Place::new("6b2c", "sh:op"), database, table);
            assert!(!other.counters.iter().any(|counter| of_key.contains(counter)), "{key} : {other:?}");
        }
    }

    #[test]
    fn a_name_which_can_be_in_the_schema_nobody_writes_stands_for_its_database() {
        let place = Place::new("6b2b", "shop");
        let of = |change: &dyn Fn(&mut Stale)| {
            let mut stale = Stale::default();
            change(&mut stale);
            stale
        };
        let database = of(&|stale| stale.database(&place, "Main"));
        for start in ["p", "Pub", "public.", ""] {
            assert_eq!(of(&|stale| stale.tables_starting(&place, "main", start)), database, "{start}");
        }
        let one = of(&|stale| stale.tables_starting(&place, "main", "public.Ord"));
        assert_eq!(one, of(&|stale| stale.tables_starting(&place, "main", "ord")), "one table of that schema");
        assert!(one.counters.is_empty() && one.starting.len() == 1);
    }

    #[test]
    fn a_start_of_keys_names_the_answers_of_a_table() {
        let table = Place::new("6b2b", "crm").key("main", "orders");
        let mut stale = Stale::default();
        assert!(stale.group(&table));
        assert_eq!(stale.groups, BTreeSet::from([table]));
        let mut stale = Stale::default();
        assert!(!stale.group("AM:temp:something:else") && stale.is_empty());
    }
}
