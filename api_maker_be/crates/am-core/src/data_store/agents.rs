//! What the agents of the sandboxes may ask of API Maker's own data (`agent.store`, [`crate::agent::STORE_ELSEWHERE`]).
//!
//! An agent opens no store : its server runs what it asks, on its own store. When the agents had the connection
//! string of MongoDB they could read and write every collection. The server now runs only what the code of an agent
//! does ([`RULES`]), and refuses the rest with a text which says what was refused :
//!
//! - **Reads** (`find`, `count`) of what the requests of an account are made of : its own document of `am_users`, its
//!   instances, schemas, hooks, custom APIs, secrets, API users, groups, events, texts… and the settings of the root
//!   user, which are the same for every account.
//! - **Writes** of what the requests leave behind them : the entries of the logs and the log of the indexes code made
//!   or removed, inserted.
//! - **Nothing else** : no other collection ; no update, `aggregate`, `distinct`, `delete`, replacement,
//!   `findAndModify`, index or catalog ; no `$where`, `$expr`, `$function` or `$jsonSchema` in a filter.
//!
//! The agent of a sandbox works for one account : the one its server started it for ([`am_sandbox::AgentOf`]), never
//! one it names itself. Its reads see the documents of that account only (the filter gets the account : `user`, `_id`
//! for `am_users`), whatever the filter says : the documents of another account are not there for it. Its writes write
//! documents of that account only. A token of another account the root user
//! lets go across accounts (`allowApiUserTokenAcrossAdminUsers`) is checked by the server for it, which answers only
//! what the check gives (`crate::instance::across`).
//!
//! The agent of a runner of the machine of the server runs the code of every account (`runOnNativeProcess`) : the same
//! rules apply to it, for every account.
//!
//! What no agent needs is never handed to one, and no filter, sort or projection may look at it ([`Rule::hidden`]) :
//! the password, the second factor and the URL of git of a person ; the database of the logs and the token of the
//! root user in the settings of the root user. The person of a token of the admin panel, which a token says the
//! password of, is checked by the server for the agent (`crate::sites::person_for_an_agent`).

use am_internal_db::{Operation, Reply};
use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use crate::app::collection;

/// Who asks : what the server started the agent for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asker {
    /// The agent of a sandbox : the account the sandbox belongs to.
    Account(ObjectId),
    /// The agent of a runner of the machine of the server : the code of every account runs there.
    Every,
}

impl Asker {
    /// What an agent asks for, as its server started it.
    ///
    /// # Errors
    ///
    /// The agent of a sandbox which was started for no account : it gets nothing.
    pub(crate) fn of(agent: &am_sandbox::AgentOf) -> Result<Self, String> {
        if agent.native {
            return Ok(Self::Every);
        }
        ObjectId::parse_str(&agent.account).map(Self::Account).map_err(|_| {
            "The agent of this sandbox was started for no account : it reads and writes nothing of API Maker's data."
                .to_owned()
        })
    }
}

/// What an agent may do with one collection.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rule {
    /// The collection.
    pub(crate) collection: &'static str,
    /// The field which names the account of a document : `user`, and `_id` for `am_users`. `None` : the documents are
    /// the installation's (the settings of the root user), the same for every account.
    owner: Option<&'static str>,
    /// `find` and `count`.
    pub(crate) reads: bool,
    /// `insert` of documents of the account.
    pub(crate) inserts: bool,
    /// The fields an agent is never given, and which no filter, sort or projection of an agent may name.
    pub(crate) hidden: &'static [&'static str],
}

/// The field which names the account of most documents.
const USER: &str = "user";

/// A collection the agents read.
const fn read(collection: &'static str) -> Rule {
    Rule { collection, owner: Some(USER), reads: true, inserts: false, hidden: &[] }
}

/// What a person keeps which no agent needs.
const HIDDEN_OF_A_PERSON: &[&str] = &["password", "mfa", "gitUrlWithCredentials"];

/// What the settings of the root user keep which no agent needs : credentials of other services.
const HIDDEN_OF_THE_ROOT: &[&str] =
    &["logDatabaseConnectionString", "rootUserCommunicationToken", "operateUsingApi", "universalLoginCaptcha"];

/// Everything an agent may ask of the store : what the code of an agent does (`crate::agent`, `crate::sys`,
/// `crate::instance`, `crate::system`, `crate::logs`). A collection which is not here is neither read nor written by an
/// agent.
pub(crate) static RULES: [Rule; 22] = [
    // What the requests of an account are made of : read.
    Rule { owner: Some("_id"), hidden: HIDDEN_OF_A_PERSON, ..read(collection::USERS) },
    read(collection::INSTANCES),
    read(collection::SCHEMAS),
    read(collection::SECRETS),
    read(collection::GROUPS),
    read(collection::API_USERS),
    read(collection::AUTH_PROVIDERS),
    read(collection::CUSTOM_APIS),
    read(collection::EVENTS),
    read(collection::WEB_SOCKET_EVENTS),
    read(collection::INSTANCE_API_SETTINGS),
    read(collection::INSTANCE_API_HOOKS),
    read(collection::INSTANCE_HOOKS),
    read(collection::DATABASE_HOOKS),
    read(collection::COLLECTION_HOOKS),
    read(collection::SYSTEM_API_SETTINGS),
    read(collection::SYSTEM_API_HOOKS),
    read(collection::UTILITY_CLASSES),
    read(collection::LOG_PROFILES),
    // The settings of the installation : the same for every account, read.
    Rule { owner: None, hidden: HIDDEN_OF_THE_ROOT, ..read(collection::ROOT_USER_SETTINGS) },
    // What the requests leave behind them.
    Rule { inserts: true, ..read(collection::INDEX_CREATE_LOGS) },
    Rule { reads: false, inserts: true, ..read(crate::logs::store::ENTRIES) },
];

/// What may not appear in a filter, a sort or a projection of an agent : code the database would run, and what reaches
/// other collections.
const NEVER: [&str; 10] = [
    "$where",
    "$expr",
    "$function",
    "$accumulator",
    "$jsonSchema",
    "$lookup",
    "$graphLookup",
    "$unionWith",
    "$out",
    "$merge",
];

/// What the agent may run of `operation` : the operation as the server runs it (a read limited to the documents of the
/// account of the agent), and the fields of the documents of its answer which are taken out
/// ([`without`]).
///
/// # Errors
///
/// What is refused, in words.
pub(crate) fn allowed(asker: Asker, operation: Operation) -> Result<(Operation, &'static [&'static str]), String> {
    let Some(collection) = operation.collection() else {
        return match operation {
            Operation::Ping => Ok((Operation::Ping, &[])),
            other => Err(format!("An agent may not run '{}' on the store of API Maker.", name_of(&other))),
        };
    };
    let Some(rule) = RULES.iter().find(|rule| rule.collection == collection) else {
        return Err(format!(
            "An agent may not read or write '{collection}' : it is no part of what the code of an account works with."
        ));
    };
    match operation {
        Operation::Find { collection, mut spec } => {
            rule.may(rule.reads, "read")?;
            rule.looks_at(&spec.filter)?;
            for part in [spec.sort.as_ref(), spec.projection.as_ref()].into_iter().flatten() {
                rule.looks_at(part)?;
            }
            spec.filter = rule.scoped(asker, spec.filter);
            Ok((Operation::Find { collection, spec }, rule.hidden))
        }
        Operation::Count { collection, filter, skip, limit, max_time } => {
            rule.may(rule.reads, "count")?;
            rule.looks_at(&filter)?;
            let filter = rule.scoped(asker, filter);
            Ok((Operation::Count { collection, filter, skip, limit, max_time }, &[]))
        }
        Operation::Insert { collection, documents, ordered } => {
            rule.may(rule.inserts, "insert into")?;
            for document in &documents {
                rule.owned(asker, document.get(rule.owner.unwrap_or(USER)))?;
            }
            Ok((Operation::Insert { collection, documents, ordered }, &[]))
        }
        other => Err(format!("An agent may not run '{}' on '{}'.", name_of(&other), rule.collection)),
    }
}

impl Rule {
    /// Refuses what the rule does not allow.
    fn may(&self, allowed: bool, what: &str) -> Result<(), String> {
        if allowed {
            return Ok(());
        }
        let may = match (self.reads, self.inserts) {
            (true, false) => "it may only read it",
            (false, true) => "it may only add what its requests leave behind them",
            _ => "it may only read it and add what its requests leave behind them",
        };
        Err(format!("An agent may not {what} '{}' : {may}.", self.collection))
    }

    /// Refuses a filter, a sort or a projection which names what an agent never sees, or asks the database to run
    /// code or to reach other collections.
    fn looks_at(&self, part: &Document) -> Result<(), String> {
        for (key, value) in part {
            if NEVER.contains(&key.as_str()) {
                return Err(format!("An agent may not use '{key}' in what it asks of '{}'.", self.collection));
            }
            if let Some(hidden) = self.hidden.iter().find(|hidden| names(key, hidden)) {
                return Err(format!("An agent may not look at '{hidden}' of '{}'.", self.collection));
            }
            self.looks_at_value(value)?;
        }
        Ok(())
    }

    fn looks_at_value(&self, value: &Bson) -> Result<(), String> {
        match value {
            Bson::Document(inner) => self.looks_at(inner),
            Bson::Array(items) => items.iter().try_for_each(|item| self.looks_at_value(item)),
            _ => Ok(()),
        }
    }

    /// Refuses a document an agent writes for another account than its own : the account the document names (`named`,
    /// its field [`Rule::owner`]) has to be the one of the agent. Any account for the agent of a runner of the machine
    /// of the server.
    fn owned(&self, asker: Asker, named: Option<&Bson>) -> Result<(), String> {
        let Asker::Account(account) = asker else { return Ok(()) };
        if named.is_some_and(|named| is_the(named, account)) {
            return Ok(());
        }
        let owner = self.owner.unwrap_or(USER);
        Err(format!(
            "An agent may only write documents of its own account into '{}' : '{owner}' has to be {account}.",
            self.collection
        ))
    }

    /// A filter of the agent of a sandbox, limited to the documents of its account : as it is when it names the
    /// account already, else with the account added (`$and` when the filter names the field of the account another
    /// way). The documents of the installation and the agent of a runner of the machine of the server : as it is.
    fn scoped(&self, asker: Asker, mut filter: Document) -> Document {
        let (Asker::Account(account), Some(owner)) = (asker, self.owner) else { return filter };
        // The account is kept by its id, or by the text of its id.
        let of_account = doc! { "$in": [account, account.to_hex()] };
        match filter.get(owner) {
            Some(named) if is_the(named, account) => filter,
            Some(_) => doc! { "$and": [filter, { owner: of_account }] },
            None => {
                filter.insert(owner, of_account);
                filter
            }
        }
    }
}

/// Whether `key` (of a filter : `a`, `a.b`) is the field `field` or a field inside it.
fn names(key: &str, field: &str) -> bool {
    key.strip_prefix(field).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// Whether a value is the account : its id, or the text of its id.
fn is_the(value: &Bson, account: ObjectId) -> bool {
    match value {
        Bson::ObjectId(id) => *id == account,
        Bson::String(text) => *text == account.to_hex(),
        _ => false,
    }
}

/// The name of an operation, as it crosses the pipe (`find`, `aggregate`).
fn name_of(operation: &Operation) -> String {
    operation.to_document().get_str("op").unwrap_or("?").to_owned()
}

/// A reply without the fields an agent is never given.
pub(crate) fn without(reply: Reply, hidden: &[&str]) -> Reply {
    if hidden.is_empty() {
        return reply;
    }
    let strip = |mut document: Document| {
        for field in hidden {
            document.remove(*field);
        }
        document
    };
    match reply {
        Reply::Documents(documents) => Reply::Documents(documents.into_iter().map(strip).collect()),
        Reply::One(Some(document)) => Reply::One(Some(strip(document))),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use am_internal_db::{FindSpec, Modify, UpdateModifications};

    use super::*;

    fn account() -> ObjectId {
        ObjectId::parse_str("65a000000000000000000001").expect("an id")
    }

    fn other() -> ObjectId {
        ObjectId::parse_str("65a000000000000000000002").expect("an id")
    }

    fn find(collection: &str, filter: Document) -> Operation {
        Operation::Find { collection: collection.to_owned(), spec: FindSpec { filter, ..FindSpec::default() } }
    }

    fn filter_of(operation: &Operation) -> Document {
        match operation {
            Operation::Find { spec, .. } => spec.filter.clone(),
            Operation::Count { filter, .. } => filter.clone(),
            other => panic!("no filter : {other:?}"),
        }
    }

    #[test]
    fn the_agent_of_a_sandbox_is_the_account_its_server_started_it_for() {
        let of = |account: &str, native: bool| Asker::of(&am_sandbox::AgentOf { account: account.to_owned(), native });
        assert_eq!(of(&account().to_hex(), false), Ok(Asker::Account(account())));
        assert_eq!(of("", true), Ok(Asker::Every));
        assert_eq!(of(&account().to_hex(), true), Ok(Asker::Every), "a runner of the machine of the server");
        for nothing in ["", "a", "not an id"] {
            let refused = of(nothing, false).expect_err("no account");
            assert!(refused.contains("started for no account"), "{refused}");
        }
    }

    #[test]
    fn every_rule_is_of_its_own_collection_and_allows_something() {
        for (at, rule) in RULES.iter().enumerate() {
            assert!(
                !RULES[at + 1..].iter().any(|later| later.collection == rule.collection),
                "{} once",
                rule.collection
            );
            assert!(rule.reads || rule.inserts, "{}", rule.collection);
        }
        // Only the settings of the root user belong to no account, and agents only read them.
        for rule in RULES.iter().filter(|rule| rule.owner.is_none()) {
            assert_eq!(rule.collection, collection::ROOT_USER_SETTINGS);
            assert!(!rule.inserts);
        }
    }

    #[test]
    fn a_read_of_the_agent_of_a_sandbox_sees_its_account_only() {
        let asker = Asker::Account(account());
        let of_account = doc! { "$in": [account(), account().to_hex()] };
        // A filter which names no account : the account is added.
        let (scoped, hidden) = allowed(asker, find(collection::INSTANCES, doc! { "name": "live" })).expect("read");
        assert_eq!(filter_of(&scoped), doc! { "name": "live", "user": of_account.clone() });
        assert!(hidden.is_empty());
        // A filter which names the account already : as it is, by its id or the text of its id.
        for named in [Bson::ObjectId(account()), Bson::String(account().to_hex())] {
            let filter = doc! { "user": named, "active": true };
            let (scoped, _) = allowed(asker, find(collection::SECRETS, filter.clone())).expect("read");
            assert_eq!(filter_of(&scoped), filter);
        }
        // Another account, or the account named another way : both have to hold, which finds nothing of another.
        for named in [Bson::ObjectId(other()), Bson::Document(doc! { "$ne": account() })] {
            let filter = doc! { "user": named };
            let (scoped, _) = allowed(asker, find(collection::SCHEMAS, filter.clone())).expect("read");
            assert_eq!(filter_of(&scoped), doc! { "$and": [filter, { "user": of_account.clone() }] });
        }
        // A person : by its id. A count too.
        let (scoped, hidden) =
            allowed(asker, find(collection::USERS, doc! { "apiPath": "shop", "active": true })).expect("read");
        assert_eq!(filter_of(&scoped), doc! { "apiPath": "shop", "active": true, "_id": of_account.clone() });
        assert_eq!(hidden, HIDDEN_OF_A_PERSON);
        let count = Operation::Count {
            collection: collection::INDEX_CREATE_LOGS.to_owned(),
            filter: doc! { "indexName": "by_name" },
            skip: None,
            limit: None,
            max_time: Some(Duration::from_secs(1)),
        };
        let (scoped, _) = allowed(asker, count).expect("count");
        assert_eq!(filter_of(&scoped), doc! { "indexName": "by_name", "user": of_account });
        // The settings of the root user are the installation's : read as they are asked, without what is hidden.
        let (scoped, hidden) =
            allowed(asker, find(collection::ROOT_USER_SETTINGS, doc! { "active": true })).expect("read");
        assert_eq!(filter_of(&scoped), doc! { "active": true });
        assert_eq!(hidden, HIDDEN_OF_THE_ROOT);
    }

    #[test]
    fn the_agent_of_a_runner_of_the_machine_of_the_server_reads_every_account_by_the_same_rules() {
        let filter = doc! { "user": other(), "name": "live" };
        let (scoped, _) = allowed(Asker::Every, find(collection::INSTANCES, filter.clone())).expect("read");
        assert_eq!(filter_of(&scoped), filter);
        // The same refusals.
        for refused in [
            Operation::Insert { collection: collection::USERS.to_owned(), documents: vec![doc! {}], ordered: true },
            find(collection::USER_SESSIONS, doc! {}),
            Operation::DropDatabase,
        ] {
            assert!(allowed(Asker::Every, refused).is_err());
        }
    }

    #[test]
    fn an_agent_never_sees_what_it_does_not_need_nor_looks_at_it() {
        let asker = Asker::Account(account());
        for (collection, field) in [
            (collection::USERS, "password"),
            (collection::USERS, "mfa.secret"),
            (collection::USERS, "gitUrlWithCredentials"),
            (collection::ROOT_USER_SETTINGS, "logDatabaseConnectionString"),
        ] {
            // In a filter, deep in it, in a sort, in a projection, in a count.
            let filters = [
                doc! { field: { "$regex": "^a" } },
                doc! { "$or": [{ "active": true }, { field: { "$exists": true } }] },
            ];
            for filter in filters {
                let refused = allowed(asker, find(collection, filter)).expect_err("refused");
                assert!(refused.contains("may not look at"), "{refused}");
            }
            for spec in [
                FindSpec { sort: Some(doc! { field: 1 }), ..FindSpec::default() },
                FindSpec { projection: Some(doc! { field: 1 }), ..FindSpec::default() },
            ] {
                assert!(allowed(asker, Operation::Find { collection: collection.to_owned(), spec }).is_err());
            }
            let count = Operation::Count {
                collection: collection.to_owned(),
                filter: doc! { field: "x" },
                skip: None,
                limit: None,
                max_time: None,
            };
            assert!(allowed(asker, count).is_err());
        }
        // A field which only starts like a hidden one is no hidden one.
        assert!(allowed(asker, find(collection::USERS, doc! { "passwordChangedAt": { "$exists": true } })).is_ok());
        // What is hidden is taken out of the answer.
        let person = doc! {
            "_id": account(), "apiPath": "shop", "password": "hash", "mfa": { "secret": "x" },
            "gitUrlWithCredentials": "https://u:p@git",
        };
        let reply = without(Reply::One(Some(person.clone())), HIDDEN_OF_A_PERSON);
        assert_eq!(reply, Reply::One(Some(doc! { "_id": account(), "apiPath": "shop" })));
        let reply = without(Reply::Documents(vec![person.clone(), person]), HIDDEN_OF_A_PERSON);
        assert_eq!(reply, Reply::Documents(vec![doc! { "_id": account(), "apiPath": "shop" }; 2]));
        assert_eq!(without(Reply::Count(2), HIDDEN_OF_A_PERSON), Reply::Count(2));
    }

    #[test]
    fn an_agent_never_asks_the_database_to_run_code_or_to_reach_other_collections() {
        let asker = Asker::Account(account());
        for filter in [
            doc! { "$where": "this.user == this.user" },
            doc! { "$expr": { "$function": { "body": "function() { return true }", "args": [], "lang": "js" } } },
            doc! { "$and": [{ "$jsonSchema": { "required": ["password"] } }] },
            doc! { "name": { "$in": [{ "$where": "1" }] } },
        ] {
            let refused = allowed(asker, find(collection::SECRETS, filter.clone())).expect_err("refused");
            assert!(refused.contains("may not use '$"), "{filter} : {refused}");
        }
    }

    #[test]
    fn an_agent_writes_what_its_requests_leave_for_its_account_only() {
        let asker = Asker::Account(account());
        let insert = |collection: &str, document: Document| Operation::Insert {
            collection: collection.to_owned(),
            documents: vec![document],
            ordered: false,
        };
        // The entries of the logs, the log of the indexes : of the account.
        for collection in [crate::logs::store::ENTRIES, collection::INDEX_CREATE_LOGS] {
            assert!(allowed(asker, insert(collection, doc! { "user": account(), "n": 1 })).is_ok(), "{collection}");
            for named in [doc! { "user": other() }, doc! { "user": account().to_hex() + "0" }, doc! {}] {
                let refused = allowed(asker, insert(collection, named)).expect_err("another account");
                assert!(refused.contains("of its own account"), "{refused}");
            }
        }
        // One document of another account among many : none is written.
        let many = Operation::Insert {
            collection: crate::logs::store::ENTRIES.to_owned(),
            documents: vec![doc! { "user": account() }, doc! { "user": other() }],
            ordered: false,
        };
        assert!(allowed(asker, many).is_err());
    }

    #[test]
    fn an_agent_updates_nothing_not_even_what_it_wrote() {
        let asker = Asker::Account(account());
        for collection in [crate::logs::store::ENTRIES, collection::INDEX_CREATE_LOGS, collection::INSTANCES] {
            let updates = [
                (doc! { "user": account() }, UpdateModifications::Document(doc! { "$inc": { "n": 1 } }), false),
                (
                    doc! { "user": account() },
                    UpdateModifications::Document(doc! { "$set": { "user": other() } }),
                    false,
                ),
                (doc! {}, UpdateModifications::Pipeline(vec![doc! { "$set": { "n": 1 } }]), false),
                (doc! { "user": account().to_hex() }, UpdateModifications::Document(doc! { "$inc": { "n": 1 } }), true),
            ];
            for (filter, update, upsert) in updates {
                let operation =
                    Operation::Update { collection: collection.to_owned(), filter, update, multi: false, upsert };
                let refused = allowed(asker, operation).expect_err("refused");
                assert_eq!(refused, format!("An agent may not run 'update' on '{collection}'."));
            }
        }
    }

    #[test]
    fn what_an_agent_never_does_is_refused_in_words() {
        let asker = Asker::Account(account());
        let mine = doc! { "user": account() };
        let refused = [
            // The system collections : the persons, the secrets, the settings, the rest of the installation.
            Operation::Insert {
                collection: collection::USERS.to_owned(),
                documents: vec![doc! { "_id": account() }],
                ordered: true,
            },
            Operation::Update {
                collection: collection::USERS.to_owned(),
                filter: doc! { "_id": account() },
                update: doc! { "$set": { "userType": "ROOT" } }.into(),
                multi: false,
                upsert: false,
            },
            Operation::Update {
                collection: collection::SECRETS.to_owned(),
                filter: mine.clone(),
                update: doc! { "$set": { "keys": "x" } }.into(),
                multi: true,
                upsert: false,
            },
            Operation::Insert {
                collection: collection::SECRETS.to_owned(),
                documents: vec![mine.clone()],
                ordered: true,
            },
            Operation::Update {
                collection: collection::ROOT_USER_SETTINGS.to_owned(),
                filter: doc! { "active": true },
                update: doc! { "$set": { "passJWTOfAPIUsers": "x" } }.into(),
                multi: false,
                upsert: false,
            },
            Operation::Insert {
                collection: collection::CUSTOM_APIS.to_owned(),
                documents: vec![mine.clone()],
                ordered: true,
            },
            find(collection::USER_SESSIONS, doc! {}),
            find(collection::DEPLOYMENT_HOOKS, doc! {}),
            find("am_store_info", doc! {}),
            find(crate::logs::store::ENTRIES, mine.clone()),
            // What reads otherwise than a find or a count, deletes, replaces, or changes the catalog.
            Operation::Aggregate {
                collection: collection::SECRETS.to_owned(),
                pipeline: vec![doc! { "$match": mine.clone() }],
                max_time: None,
            },
            Operation::Distinct {
                collection: collection::USERS.to_owned(),
                field: "email".to_owned(),
                filter: doc! {},
            },
            Operation::EstimatedCount { collection: collection::USERS.to_owned() },
            Operation::Delete {
                collection: collection::INDEX_CREATE_LOGS.to_owned(),
                filter: mine.clone(),
                multi: true,
            },
            Operation::Replace {
                collection: collection::INDEX_CREATE_LOGS.to_owned(),
                filter: mine.clone(),
                replacement: mine.clone(),
                upsert: false,
            },
            Operation::FindAndModify {
                collection: collection::INSTANCES.to_owned(),
                filter: mine,
                modify: Modify::Delete,
                sort: None,
                projection: None,
                upsert: false,
                return_new: false,
            },
            Operation::CreateIndexes {
                collection: crate::logs::store::ENTRIES.to_owned(),
                indexes: vec![doc! { "key": { "a": 1 } }],
            },
            Operation::ListIndexes { collection: collection::USERS.to_owned() },
            Operation::DropIndex { collection: collection::USERS.to_owned(), name: None },
            Operation::DropCollection { collection: collection::SECRETS.to_owned() },
            Operation::CreateCollection { collection: "am_mine".to_owned() },
            Operation::ListCollections,
            Operation::Info,
            Operation::DropDatabase,
        ];
        for operation in refused {
            let said = format!("{operation:?}");
            let refused = allowed(asker, operation).expect_err(&said);
            assert!(refused.starts_with("An agent may"), "{refused}");
        }
        // A ping is how an agent finds its server : always answered.
        assert!(allowed(asker, Operation::Ping).is_ok());
    }
}
