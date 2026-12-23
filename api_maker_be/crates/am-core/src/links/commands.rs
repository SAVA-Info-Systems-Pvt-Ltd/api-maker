//! What a command of MongoDB does to the documents of collections, and which ones it reads : what [`super::sql`] says of a
//! statement.

use bson::{Bson, Document};

use super::sql::{Columns, Defined, Does, Event, Name, Write};
use crate::instance::pipeline::{self, Named};

/// Commands which only read, whose answer is about the server or a database, not about documents.
#[rustfmt::skip]
const ABOUT_THE_SERVER: [&str; 34] = [
    "ping", "hello", "ismaster", "buildinfo", "hostinfo", "serverstatus", "connectionstatus", "listdatabases", "listcommands",
    "getparameter", "getcmdlineopts", "getlog", "whatsmyuri", "features", "top", "currentop", "usersinfo", "rolesinfo",
    "replsetgetstatus", "replsetgetconfig", "getdefaultrwconcern", "getshardmap", "listshards", "balancerstatus", "dbstats",
    "dbhash", "listcollections", "listindexes", "collstats", "datasize", "validate", "plancachelistfilters", "getclusterparameter",
    "getshardversion",
];
/// Commands which change what a server is, not what it keeps.
#[rustfmt::skip]
const NO_DOCUMENTS: [&str; 46] = [
    "killcursors", "killop", "killsessions", "killallsessions", "killallsessionsbypattern", "startsession", "refreshsessions",
    "endsessions", "fsync", "fsyncunlock", "logrotate", "logapplicationmessage", "setparameter", "setclusterparameter", "profile",
    "createuser", "updateuser", "dropuser", "dropallusersfromdatabase", "grantrolestouser", "revokerolesfromuser", "createrole",
    "updaterole", "droprole", "dropallrolesfromdatabase", "grantprivilegestorole", "revokeprivilegesfromrole", "grantrolestorole",
    "revokerolesfromrole", "invalidateusercache", "setdefaultrwconcern", "setfeaturecompatibilityversion", "plancacheclear",
    "plancacheclearfilters", "plancachesetfilter", "replsetstepdown", "replsetfreeze", "replsetreconfig", "replsetinitiate",
    "replsetstepup", "replsetmaintenance", "replsetsyncfrom", "compact", "authenticate", "logout", "getmore",
];

/// Reads a command, which runs in the database it is sent to.
pub(crate) fn read(command: &Document) -> Does {
    let mut does = Does::default();
    let Some((name, value)) = command.iter().next() else { return does };
    let own = || value.as_str().map(|collection| Named { database: None, collection: collection.to_owned() });
    let name = name.to_lowercase();
    match name.as_str() {
        "find" | "count" | "distinct" => does.finds(own()),
        "aggregate" => {
            let stages: Vec<Document> = match command.get("pipeline") {
                Some(Bson::Array(stages)) => stages.iter().filter_map(Bson::as_document).cloned().collect(),
                _ => Vec::new(),
            };
            // (`{ aggregate: 1 }` is about no collection.)
            does.reads.extend(own().map(name_of));
            does.reads.extend(pipeline::read_by(&stages).into_iter().map(name_of));
            let says_something =
                own().is_some() || stages.first().is_some_and(|stage| stage.contains_key("$documents"));
            does.reads_unknown |= !says_something;
            if let Some(written) = pipeline::written_by(&stages) {
                does.writes_all(written);
            } else if stages.iter().any(|stage| stage.contains_key("$out") || stage.contains_key("$merge")) {
                does.writes_unknown = true;
            }
        }
        "mapreduce" => {
            does.finds(own());
            match command.get("out") {
                Some(Bson::Document(out)) if out.contains_key("inline") => {}
                Some(Bson::Document(out)) => {
                    let into = ["replace", "merge", "reduce"].iter().find_map(|how| out.get_str(how).ok());
                    let database = out.get_str("db").ok().map(str::to_owned);
                    match into {
                        Some(into) => does.writes_all(Named { database, collection: into.to_owned() }),
                        None => does.writes_unknown = true,
                    }
                }
                Some(Bson::String(into)) => does.writes_all(Named { database: None, collection: into.clone() }),
                _ => {}
            }
        }
        "explain" => {
            // (What it explains is not done.)
            if let Some(explained) = value.as_document().map(read) {
                does.reads = explained.reads;
                does.reads.extend(explained.writes.into_iter().map(|write| write.table));
            }
        }
        "insert" | "update" | "delete" | "findandmodify" => match own() {
            Some(written) => does.writes_all(written),
            None => does.writes_unknown = true,
        },
        "bulkwrite" => {
            for of in command.get_array("nsInfo").into_iter().flatten() {
                match of.as_document().and_then(|of| of.get_str("ns").ok()).and_then(whole) {
                    Some(written) => does.writes_all(written),
                    None => does.writes_unknown = true,
                }
            }
        }
        "converttocapped" | "clonecollectionascapped" => {
            let into = if name == "converttocapped" { own() } else { command.get_str("toCollection").ok().map(here) };
            match into {
                Some(into) => {
                    does.writes_all(into.clone());
                    does.changed.insert(name_of(into), Defined::Changed);
                }
                None => does.changes_tables = true,
            }
        }
        "create" | "drop" | "collmod" => match own() {
            Some(of) => {
                let becomes = if name == "drop" { Defined::Removed } else { Defined::Changed };
                does.changed.insert(name_of(of), becomes);
            }
            None => does.changes_tables = true,
        },
        "renamecollection" => {
            let to = command.get_str("to").ok();
            for of in [value.as_str(), to] {
                match of.and_then(whole) {
                    Some(of) => drop(does.changed.insert(name_of(of), Defined::Changed)),
                    None => does.changes_tables = true,
                }
            }
        }
        "createindexes" | "dropindexes" | "deleteindexes" | "reindex" => does.changes_indexes = true,
        about if ABOUT_THE_SERVER.contains(&about) => does.reads_unknown = true,
        // (The next documents of a cursor are other ones each time.)
        kept if NO_DOCUMENTS.contains(&kept) => does.acts = true,
        "dropdatabase" => (does.writes_unknown, does.changes_tables) = (true, true),
        // One of a later server, or none.
        _ => (does.writes_unknown, does.changes_tables, does.is_unknown) = (true, true, true),
    }
    does
}

fn here(collection: &str) -> Named {
    Named { database: None, collection: collection.to_owned() }
}

/// `shop.orders.archive` : the database is what stands before the first point.
fn whole(named: &str) -> Option<Named> {
    let (database, collection) = named.split_once('.')?;
    Some(Named { database: Some(database.to_owned()), collection: collection.to_owned() })
}

/// A collection, as [`super::Graph`] is asked for one a text names.
fn name_of(named: Named) -> Name {
    Name(named.database.into_iter().chain([named.collection]).map(|part| part.to_lowercase()).collect())
}

impl Does {
    fn finds(&mut self, collection: Option<Named>) {
        self.reads_unknown |= collection.is_none();
        self.reads.extend(collection.map(name_of));
    }

    /// Documents of a collection are written. (Nothing goes by which ones, or how.)
    fn writes_all(&mut self, collection: Named) {
        self.writes.insert(Write { table: name_of(collection), event: Event::Update(Columns::All) });
    }
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    /// What a command does, in short : as the tests of [`super::super::sql`] say it.
    fn said(command: &Document) -> String {
        let does = read(command);
        let name = |Name(parts): &Name| parts.join(" / ");
        let mut said: Vec<String> = does.writes.iter().map(|write| format!("~{}", name(&write.table))).collect();
        said.extend(does.reads.iter().map(|table| format!("<{}", name(table))));
        said.extend(does.changed.iter().map(|(table, becomes)| match becomes {
            Defined::Removed => format!("x{}", name(table)),
            _ => format!("!{}", name(table)),
        }));
        let more = [
            (does.writes_unknown, "~?"),
            (does.reads_unknown, "<?"),
            (does.changes_tables, "!?"),
            (does.changes_indexes, "indexes"),
            (does.acts, "acts"),
            (does.is_unknown, "anything"),
        ];
        said.extend(more.into_iter().filter(|(is, _)| *is).map(|(_, word)| word.to_owned()));
        said.join(" ")
    }

    #[test]
    fn a_command_says_which_collections_it_writes_and_reads() {
        for (command, wanted) in [
            (doc! { "find": "Orders", "filter": { "insert": 1 } }, "<orders"),
            (doc! { "count": "orders.old" }, "<orders.old"),
            (doc! { "distinct": "orders", "key": "state" }, "<orders"),
            (doc! { "insert": "orders", "documents": [{ "a": 1 }] }, "~orders"),
            (doc! { "update": "orders", "updates": [] }, "~orders"),
            (doc! { "delete": "orders", "deletes": [] }, "~orders"),
            (doc! { "findAndModify": "orders", "query": {} }, "~orders"),
            (doc! { "findandmodify": "orders", "query": {} }, "~orders"),
            (
                doc! { "bulkWrite": 1, "ops": [], "nsInfo": [{ "ns": "shop.orders" }, { "ns": "two.a.b" }] },
                "~shop / orders ~two / a.b",
            ),
            (doc! { "aggregate": "orders", "pipeline": [{ "$match": {} }], "cursor": {} }, "<orders"),
            (
                doc! { "aggregate": "orders", "pipeline": [{ "$lookup": { "from": "customers", "as": "c" } }], "cursor": {} },
                "<customers <orders",
            ),
            (
                doc! { "aggregate": "orders", "pipeline": [{ "$out": { "db": "two", "coll": "totals" } }], "cursor": {} },
                "~two / totals <orders",
            ),
            (doc! { "aggregate": "orders", "pipeline": [{ "$merge": { "into": "totals" } }] }, "~totals <orders"),
            (doc! { "aggregate": 1, "pipeline": [{ "$currentOp": {} }], "cursor": {} }, "<?"),
            (doc! { "aggregate": 1, "pipeline": [{ "$documents": [{ "a": 1 }] }], "cursor": {} }, ""),
            (doc! { "mapReduce": "orders", "out": { "inline": 1 } }, "<orders"),
            (doc! { "mapReduce": "orders", "out": "totals" }, "~totals <orders"),
            (doc! { "mapreduce": "orders", "out": { "merge": "totals", "db": "two" } }, "~two / totals <orders"),
            (doc! { "explain": { "update": "orders", "updates": [] } }, "<orders"),
            (doc! { "explain": { "aggregate": "orders", "pipeline": [{ "$unionWith": "old" }] } }, "<old <orders"),
        ] {
            assert_eq!(said(&command), wanted, "{command}");
        }
    }

    #[test]
    fn a_command_which_makes_or_removes_collections_is_told_apart() {
        for (command, wanted) in [
            (doc! { "create": "sums", "viewOn": "orders", "pipeline": [] }, "!sums"),
            (doc! { "collMod": "sums", "viewOn": "notes" }, "!sums"),
            (doc! { "drop": "sums" }, "xsums"),
            (doc! { "renameCollection": "shop.a", "to": "two.b", "dropTarget": true }, "!shop / a !two / b"),
            (doc! { "convertToCapped": "log", "size": 1 }, "~log !log"),
            (doc! { "cloneCollectionAsCapped": "log", "toCollection": "short", "size": 1 }, "~short !short"),
            (doc! { "dropDatabase": 1 }, "~? !?"),
            (doc! { "createIndexes": "orders", "indexes": [] }, "indexes"),
            (doc! { "dropIndexes": "orders", "index": "*" }, "indexes"),
        ] {
            assert_eq!(said(&command), wanted, "{command}");
        }
    }

    #[test]
    fn a_command_nobody_knows_can_do_anything() {
        assert_eq!(said(&doc! { "somethingNew": "orders" }), "~? !? anything");
        assert_eq!(said(&doc! { "ping": 1 }), "<?");
        assert_eq!(said(&doc! { "listCollections": 1 }), "<?");
        assert_eq!(said(&doc! { "getMore": 7_i64, "collection": "orders" }), "acts");
        assert_eq!(said(&doc! { "createUser": "a" }), "acts");
        assert_eq!(said(&doc! {}), "");
        assert_eq!(said(&doc! { "insert": 7 }), "~?");
    }
}
