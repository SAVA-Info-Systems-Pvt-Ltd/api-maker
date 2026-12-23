//! What a process knows of how the tables of a database hang together ([`super::Links`]) : when it is read, how long a write
//! waits for it, what makes it old, and what of the kept answers goes then.
//!
//! The tests which need servers need what the ones of [`crate::instance::kept_follow_tests`] need : else they do nothing.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use am_ddl::Kind;
use bson::oid::ObjectId;
use bson::{Document, bson, doc};
use parking_lot::Mutex;

use super::{
    FOR_A_NEW_ONE, Graph, Held, IN_USE, Links, MOST, OLD, Of, PAUSE, RETRY, SOON, WAIT, catalog, micros, table,
};
use crate::app::collection;
use crate::cache::{ONCE_MORE_AFTER, Place as At};
use crate::consts::InstanceApiKind as K;
use crate::instance::Given;
use crate::instance::kept_deep_tests::plain;
use crate::instance::kept_follow_tests::{Place, on_a_server_of, on_every_server};
use crate::links;
use crate::request::AmData;

/// How long the tests wait for something which happens in the background.
const LONG: Duration = Duration::from_secs(30);

/// What is known of the database of a test.
struct Known<'a> {
    place: &'a Place,
    am: AmData,
    kind: Kind,
}

impl<'a> Known<'a> {
    async fn of(place: &'a Place) -> Self {
        let am = place.reach().await;
        let kind = Kind::of(am.engine.name()).expect("a kind");
        Self { place, am, kind }
    }

    fn links(&self) -> &Links {
        &self.place.shop.app.links
    }

    fn database(&self) -> &str {
        &self.place.server.database
    }

    fn held(&self) -> Arc<Mutex<Held>> {
        self.links().held(Of::new(self.links().place(&self.place.shop.app, &self.am), self.kind, self.database()))
    }

    fn graph(&self) -> Option<Arc<Graph>> {
        self.held().lock().graph.clone()
    }

    /// What a request is told which waits for nothing.
    fn ask(&self, writes: bool) -> Option<Arc<Graph>> {
        self.links().of(&self.place.shop.app, &self.am, self.database(), &BTreeSet::new(), writes)
    }

    /// What one is told which wrote.
    async fn wrote(&self, also: &[&str]) -> Option<Arc<Graph>> {
        let also = also.iter().map(|database| (*database).to_owned()).collect();
        self.links().known(&self.place.shop.app, &self.am, self.database(), &also).await
    }

    /// Whether something is so of what is held, soon. (What happens in the background is not waited for in any other way.)
    async fn soon(&self, is_so: impl Fn(&Held) -> bool) -> bool {
        let until = Instant::now() + LONG;
        while !is_so(&self.held().lock()) {
            if Instant::now() > until {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        true
    }

    /// It was read, and nothing is going on.
    async fn is_quiet(&self) {
        self.wrote(&[]).await;
        assert!(self.soon(|held| held.graph.is_some() && !held.is_being_read).await, "{:?}", self.kind);
    }

    /// As if it had been read too long ago.
    fn grow_old(&self) {
        assert!(self.held().lock().read.is_some(), "it was read");
        self.links().grow_old();
    }

    /// Writes a note with an API.
    async fn write_a_note(&self, name: &str) {
        self.place.call("notes", plain(K::UpdateById), bson!({ "name": name })).await;
    }

    /// The statement which makes the view of the notes show the orders.
    fn other_view(&self) -> &'static str {
        "CREATE OR REPLACE VIEW all_notes AS SELECT id, name FROM orders"
    }
}

/// What the tests say of a server when something is not so.
struct Wrong(&'static str, Vec<String>);

impl Wrong {
    fn unless(&mut self, is_so: bool, what: &str) {
        if !is_so {
            self.1.push(format!("{} : {what}", self.0));
        }
    }
}

/// Who asks first is told nothing, and reads it in the background. Who wrote waits for that. From then on everybody is given
/// the same, and nothing is read again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_hangs_together_is_read_once_somebody_asks() {
    on_every_server("asks", async |place| {
        let known = Known::of(&place).await;
        let mut wrong = Wrong(place.server.kind, Vec::new());
        known.links().start_anew();
        let version = known.links().version();
        wrong.unless(known.ask(false).is_none(), "nobody can know yet");
        let graph = known.wrote(&[]).await;
        wrong.unless(graph.is_some(), "who wrote waits for it");
        known.is_quiet().await;
        wrong.unless(known.links().version() > version, "another version once it is known");
        let (version, read) = (known.links().version(), known.held().lock().read.map(|(at, _)| at));
        for writes in [false, true] {
            let same = known.ask(writes).zip(graph.clone()).is_some_and(|(a, b)| Arc::ptr_eq(&a, &b));
            wrong.unless(same, "everybody is given the same");
        }
        wrong.unless(!known.held().lock().is_being_read, "it is not read again");
        wrong.unless(known.links().version() == version, "nothing else is known");
        wrong.unless(known.held().lock().read.map(|(at, _)| at) == read, "it was read once");
        // What nothing uses is forgotten.
        known.links().sweep(LONG);
        wrong.unless(known.graph().is_some(), "it is in use");
        known.links().sweep(Duration::ZERO);
        wrong.unless(known.graph().is_none(), "nothing used it");
        place.close().await;
        wrong.1
    })
    .await;
}

/// A table which somebody made with another tool changes nothing of what is kept. A view he changed does : every answer of the
/// database goes once that is known, which is with a write a minute later ([`Links::look_again`] : or without one).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_another_tool_changed_is_known_with_a_later_write() {
    on_every_server("another_tool", async |place| {
        let known = Known::of(&place).await;
        let mut wrong = Wrong(place.server.kind, Vec::new());
        known.is_quiet().await;
        let later = table(known.database(), "", "later");
        let has_it = |held: &Held| held.graph.as_ref().is_some_and(|graph| graph.has(&later)) && !held.is_being_read;
        place.run("CREATE TABLE later (id INT PRIMARY KEY)").await;
        known.write_a_note("one").await;
        wrong.unless(!known.held().lock().is_being_read, "it was read a moment ago");

        let first = place.rows("totals").await;
        place.run("UPDATE totals SET name = 77").await;
        known.grow_old();
        wrong.unless(known.ask(false).is_some(), "who reads is given what is known");
        wrong.unless(!known.held().lock().is_being_read, "who reads does not have it read again");
        known.write_a_note("two").await;
        wrong.unless(known.soon(has_it).await, "the table is known");
        wrong.unless(place.rows("totals").await == first, "a table more makes nothing old");

        place.run(known.other_view()).await;
        let before = known.graph();
        known.grow_old();
        known.write_a_note("three").await;
        let is_another = |held: &Held| {
            let same = held.graph.as_ref().zip(before.as_ref()).is_some_and(|(now, then)| Arc::ptr_eq(now, then));
            held.graph.is_some() && !same && !held.is_being_read
        };
        wrong.unless(known.soon(is_another).await, "the view is known");
        let next = place.rows("totals").await;
        wrong.unless(next.contains("77"), &format!("everything goes with the change : {next}"));

        // From now on the view goes with the orders.
        let shown = place.rows("all_notes").await;
        place.call("orders", plain(K::UpdateById), bson!({ "name": "seen" })).await;
        let next = place.rows("all_notes").await;
        wrong.unless(next.contains("seen"), &format!("the view shows the orders : {shown}, {next}"));
        place.close().await;
        wrong.1
    })
    .await;
}

/// A trigger or a function which another tool made a moment ago does what nobody knows : who wrote, or called it, was told less
/// than was changed. What he went by is read again once it is old, though nobody writes any more, and everything goes then.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_somebody_wrote_by_is_looked_at_once_more() {
    on_every_server("once_more", async |place| {
        let known = Known::of(&place).await;
        let mut wrong = Wrong(place.server.kind, Vec::new());
        // (With the first call of an account its databases are read once more : until then nobody told of their changes.)
        place.rows("notes").await;
        tokio::time::sleep(SOON * 2).await;
        known.is_quiet().await;
        // Whether it is read again once it is old.
        let looked = async || {
            let fresh = known.held().lock().read;
            known.grow_old();
            let old = known.held().lock().read;
            known.links().look_again(&place.shop.app);
            let is_read = {
                let held = known.held();
                let mut held = held.lock();
                let is_read = held.is_being_read || held.read != old;
                if !is_read {
                    held.read = fresh;
                }
                is_read
            };
            assert!(known.soon(|held| !held.is_being_read).await, "{:?}", known.kind);
            is_read
        };
        known.links().look_again(&place.shop.app);
        wrong.unless(!known.held().lock().is_being_read, "somebody wrote, by what was read a moment ago");
        wrong.unless(looked().await, "somebody wrote by it");
        wrong.unless(!looked().await, "nobody wrote since");

        let trigger = match known.kind {
            Kind::PostgreSql => {
                "CREATE FUNCTION note_too() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN INSERT INTO changes (name) VALUES ('a note'); RETURN NULL; END $$; CREATE TRIGGER notes_too AFTER UPDATE ON notes FOR EACH ROW EXECUTE FUNCTION note_too()"
            }
            _ => "CREATE TRIGGER notes_too AFTER UPDATE ON notes FOR EACH ROW INSERT INTO changes (name) VALUES ('a note')",
        };
        let first = place.rows("changes").await;
        for statement in trigger.split_inclusive("$$; ") {
            place.run(statement.trim_end_matches("; ")).await;
        }
        known.write_a_note("one").await;
        wrong.unless(place.rows("changes").await == first, "nobody knows the trigger yet");
        wrong.unless(looked().await, "somebody wrote since it was read");
        let next = place.rows("changes").await;
        wrong.unless(next.contains("a note"), &format!("the trigger is known : {next}"));

        // A function, whose statement nobody was told of either.
        let (makes, calls) = match known.kind {
            Kind::PostgreSql => (
                "CREATE FUNCTION rename_notes() RETURNS void LANGUAGE sql AS $$ UPDATE notes SET name = 'by it' $$",
                "SELECT rename_notes()",
            ),
            _ => ("CREATE PROCEDURE rename_notes() UPDATE notes SET name = 'by it'", "CALL rename_notes()"),
        };
        place.rows("all_notes").await;
        place.run(makes).await;
        place.execute(calls).await;
        looked().await;
        let next = place.rows("all_notes").await;
        wrong.unless(next.contains("by it"), &format!("the function is known : {next}"));
        place.close().await;
        wrong.1
    })
    .await;
}

/// What is changed through API Maker is forgotten at once and read again a moment later, once for many changes, and only when
/// it was used not long ago.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_api_maker_changed_is_read_again_at_once() {
    const CHANGES: u64 = 8;
    on_every_server("changed", async |place| {
        let known = Known::of(&place).await;
        let app = &place.shop.app;
        let mut wrong = Wrong(place.server.kind, Vec::new());
        known.is_quiet().await;
        let version = known.links().version();
        for _ in 0..CHANGES {
            links::changed(app, &known.am, Some(known.database())).await;
            wrong.unless(known.graph().is_none(), "nobody knows by now");
        }
        wrong.unless(known.soon(|held| held.graph.is_some() && !held.is_being_read).await, "it is read, unasked");
        tokio::time::sleep(SOON * 2).await;
        let read = known.links().version() - version - CHANGES;
        wrong.unless((1..CHANGES).contains(&read), &format!("{CHANGES} changes were read {read} times"));

        // Nothing used it for long : it waits for somebody who asks.
        known.held().lock().used = Instant::now().checked_sub(IN_USE + Duration::from_secs(1));
        links::changed(app, &known.am, Some(known.database())).await;
        tokio::time::sleep(SOON * 3).await;
        let held = known.held();
        wrong.unless(held.lock().graph.is_none() && !held.lock().is_being_read, "nothing used it");
        wrong.unless(known.wrote(&[]).await.is_some(), "somebody asks");
        place.close().await;
        wrong.1
    })
    .await;
}

/// A change is told once more some seconds later : a server which had not heard of it yet can have kept an answer made as
/// things were before. A view which shows something else now : what is kept of it. A trigger which is gone : everything.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_change_is_told_once_more() {
    on_every_server("once_more", async |place| {
        let known = Known::of(&place).await;
        let mut wrong = Wrong(place.server.kind, Vec::new());
        let gone = match known.kind {
            Kind::PostgreSql => "DROP TRIGGER orders_changed ON orders",
            _ => "DROP TRIGGER orders_u",
        };
        for (change, table, stays) in [(known.other_view(), "all_notes", Some("totals")), (gone, "totals", None)] {
            place.fill().await;
            known.is_quiet().await;
            let begun = Instant::now();
            let Given::Envelope(done) = place.execute(change).await else { panic!("an envelope") };
            assert_eq!(done.get("success"), Some(&bson::Bson::Boolean(true)), "{change} : {done}");
            // Another server keeps an answer now, which says what was there before.
            let first = place.rows(table).await;
            let first_of_all = place.rows("totals").await;
            place.run("DELETE FROM totals").await;
            place.run("DELETE FROM orders").await;
            let is_kept = place.rows(table).await == first;
            wrong.unless(is_kept || begun.elapsed() > ONCE_MORE_AFTER, &format!("{change} : it is kept at first"));
            let mut next = first.clone();
            while next == first && begun.elapsed() < LONG {
                tokio::time::sleep(Duration::from_millis(50)).await;
                next = place.rows(table).await;
            }
            wrong.unless(next == "[]", &format!("{change} : nobody wrote since : {next}"));
            wrong.unless(begun.elapsed() >= ONCE_MORE_AFTER, &format!("{change} : a while later"));
            if stays.is_some() {
                let all = place.rows("totals").await;
                wrong.unless(all == first_of_all, &format!("{change} : the view alone : {all}"));
            }
        }
        place.close().await;
        wrong.1
    })
    .await;
}

/// Another server hears of a change, of the database it is about.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_another_process_forgets_what_was_changed() {
    on_every_server("heard", async |place| {
        let known = Known::of(&place).await;
        let app = &place.shop.app;
        let mut wrong = Wrong(place.server.kind, Vec::new());
        let (other, _root) = crate::testing::another_server(app, &[("uniqueServerId", "other")]).await;
        let redis = std::env::var("AM_TEST_REDIS").expect("a Redis");
        let (host, port) = redis.split_once(':').expect("host:port");
        let client = am_meta::events::client(host, port.parse().expect("a port"), "").expect("a client");
        let hears = tokio::spawn(am_meta::events::listen(client, Arc::clone(other.meta.cache()), "other".to_owned()));
        while !other.meta.cache().is_enabled() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let there = async || other.links.known(&other, &known.am, known.database(), &BTreeSet::new()).await;
        wrong.unless(there().await.is_some(), "the other server knows it");
        let of = Of::new(known.links().place(app, &known.am), known.kind, known.database());
        let is_known = || other.links.held(of.clone()).lock().graph.is_some();
        // (Not read again : it is seen that it was forgotten.)
        let not_in_use = || other.links.held(of.clone()).lock().used = None;
        let soon = async |is_so: bool| {
            let until = Instant::now() + LONG;
            while is_known() != is_so && Instant::now() < until {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            is_known() == is_so
        };
        not_in_use();
        links::changed(app, &known.am, Some(known.database())).await;
        wrong.unless(soon(false).await, "it hears of the change");

        // Of another instance, and, where connections are to one database, of another database.
        wrong.unless(there().await.is_some(), "it is read again");
        not_in_use();
        let instance = of.place.instance().to_owned();
        wrong.unless(other.links.heard(&other, &format!("links:{instance}2")), "a change of another instance");
        wrong.unless(is_known(), "of another instance");
        other.links.heard(&other, &format!("links:{instance}\nanother"));
        let is_one = matches!(known.kind, Kind::PostgreSql | Kind::MongoDb);
        wrong.unless(is_known() == is_one, "of another database");
        wrong.unless(!other.links.heard(&other, &format!("{instance}|orders")), "a changed table is something else");
        hears.abort();
        drop(other);
        place.close().await;
        wrong.1
    })
    .await;
}

/// Where a connection reaches every database of its server, one more is read besides the ones which are known.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_database_more_is_read_besides_the_others() {
    on_every_server("more", async |place| {
        let known = Known::of(&place).await;
        let mut wrong = Wrong(place.server.kind, Vec::new());
        let three = format!("{}_three", known.database().to_lowercase());
        let (make, view, remove) = match known.kind {
            Kind::MySql | Kind::MariaDb => (
                format!("CREATE DATABASE `{three}`"),
                format!("CREATE VIEW `{three}`.of_notes AS SELECT id, name FROM `{}`.notes", known.database()),
                format!("DROP DATABASE `{three}`"),
            ),
            _ => {
                place.close().await;
                return Vec::new();
            }
        };
        place.run(&make).await;
        place.run(&view).await;
        known.is_quiet().await;
        let own = table(known.database(), "", "notes");
        let of_notes = table(&three, "", "of_notes");
        let shows =
            |graph: &Graph| graph.follow(&own, &crate::instance::written::any_event()).tables.contains(&of_notes);
        let before = known.held().lock().read.map(|(at, _)| at);
        wrong.unless(known.graph().is_some_and(|graph| !shows(&graph)), "nobody asked for it");
        let graph = known.wrote(&[&three]).await;
        wrong.unless(graph.is_some_and(|graph| shows(&graph)), "a view of another database");
        wrong.unless(known.held().lock().read.map(|(at, _)| at) == before, "the others are not read again");
        // It is asked for with them from now on.
        known.links().forget(&place.shop.app, None, |_| true);
        let graph = known.wrote(&[]).await;
        wrong.unless(graph.is_some_and(|graph| shows(&graph)), "with the others");
        place.run(&remove).await;
        place.close().await;
        wrong.1
    })
    .await;
}

/// A routine which only a statement of somebody calls is read with that statement, and with everything else from then on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_a_statement_calls_is_read_with_it() {
    on_every_server("calls", async |place| {
        let known = Known::of(&place).await;
        let app = &place.shop.app;
        let mut wrong = Wrong(place.server.kind, Vec::new());
        let (make, call) = match known.kind {
            Kind::MySql | Kind::MariaDb => {
                ("CREATE PROCEDURE apart() UPDATE notes SET name = 'called' WHERE id = 1", "CALL apart()")
            }
            _ => (
                "CREATE FUNCTION apart() RETURNS void LANGUAGE sql AS $$ UPDATE notes SET name = 'called' WHERE id = 1 $$",
                "SELECT apart()",
            ),
        };
        place.run(make).await;
        known.links().start_anew();
        known.is_quiet().await;
        let does = links::sql::read_any(known.kind, call);
        let homes = known.links().homes(app, &known.am, known.database()).await;
        let named = BTreeSet::new();
        let unread = known.graph().expect("known").follow_text(&does, &homes[0]).unread.len();
        wrong.unless(unread == 1, &format!("{unread} routines are to be read"));
        let reached = known.links().followed(app, &known.am, &homes, &does, Some(&named)).await;
        let notes = table(known.database(), "", "notes");
        let writes_notes = |reached: &links::Reached| reached.tables.contains(&notes) && reached.databases.is_empty();
        let is_followed = reached.as_ref().is_some_and(|(reached, _)| writes_notes(reached));
        wrong.unless(is_followed, &format!("what it writes : {reached:?}"));
        wrong.unless(known.held().lock().called.len() == 1, "it is noted");
        known.links().forget(app, None, |_| true);
        known.is_quiet().await;
        let reached = known.graph().expect("known").follow_text(&does, &homes[0]);
        wrong.unless(reached.is_followed() && writes_notes(&reached), "it is read with the rest");

        // And so what is kept goes with it.
        let first = place.rows("all_notes").await;
        let Given::Envelope(_) = place.execute(call).await else { panic!("an envelope") };
        let next = place.rows("all_notes").await;
        wrong.unless(next.contains("called"), &format!("{first} : {next}"));
        place.close().await;
        wrong.1
    })
    .await;
}

/// Somebody's function can have the name of one every database has (`log(text)`) : what it writes is followed all the same, by a
/// trigger and by a statement. One which called it before anybody knew the database is told of once somebody does.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_function_with_the_name_of_one_of_the_database_is_followed() {
    on_a_server_of("POSTGRE_SQL_DB", "called_so", async |place| {
        let known = Known::of(&place).await;
        let mut wrong = Wrong(place.server.kind, Vec::new());
        for made in [
            "CREATE FUNCTION log(text) RETURNS text LANGUAGE plpgsql AS
                $$ BEGIN INSERT INTO changes (name) VALUES ($1); RETURN $1; END $$",
            "CREATE FUNCTION visit_logged() RETURNS trigger LANGUAGE plpgsql AS
                $$ BEGIN PERFORM log(NEW.name::text); RETURN NEW; END $$",
            "CREATE TRIGGER visits_logged AFTER UPDATE ON visits FOR EACH ROW EXECUTE FUNCTION visit_logged()",
        ] {
            place.run(made).await;
        }
        known.links().start_anew();
        known.is_quiet().await;
        place.rows("changes").await;
        place.call("visits", plain(K::UpdateById), bson!({ "name": "by a trigger" })).await;
        let rows = place.rows("changes").await;
        wrong.unless(rows.contains("by a trigger"), &format!("what a trigger calls : {rows}"));
        let Given::Envelope(_) = place.execute("SELECT log('by a statement')").await else { panic!("an envelope") };
        let rows = place.rows("changes").await;
        wrong.unless(rows.contains("by a statement"), &format!("what a statement calls : {rows}"));

        // Nobody made one with this name : nothing goes.
        place.run("INSERT INTO changes (name) VALUES ('unseen')").await;
        let Given::Envelope(_) = place.execute("SELECT length('by a statement')").await else { panic!("an envelope") };
        let rows = place.rows("changes").await;
        wrong.unless(!rows.contains("unseen"), &format!("a function of the database : {rows}"));

        // A process which starts : answers are kept, and nobody knows the database yet.
        known.links().start_anew();
        place.shop.app.written.forget();
        let Given::Envelope(_) = place.execute("SELECT log('by one nobody knew')").await else { panic!("an envelope") };
        // (Everything goes once the database is read : that has only begun.)
        let mut rows = place.rows("changes").await;
        let until = Instant::now() + LONG;
        while !rows.contains("by one nobody knew") && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(20)).await;
            rows = place.rows("changes").await;
        }
        wrong.unless(rows.contains("by one nobody knew"), &format!("before anybody knew : {rows}"));
        place.close().await;
        wrong.1
    })
    .await;
}

/// A table which was made with another tool is asked for the first time : what is known is read again for it, when that was not
/// done a moment ago. For one which is not there, too, though not with each request.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_table_nobody_knows_is_looked_for() {
    on_every_server("nobody_knows", async |place| {
        let known = Known::of(&place).await;
        let app = &place.shop.app;
        let mut wrong = Wrong(place.server.kind, Vec::new());
        known.is_quiet().await;
        place.run("CREATE VIEW later AS SELECT id, name FROM orders").await;
        let by = |time: Duration| {
            let held = known.held();
            let mut held = held.lock();
            let (at, took) = held.read.expect("it was read");
            held.read = Some((at.checked_sub(time.max(took * PAUSE)).expect("a computer which runs for longer"), took));
        };
        let meet = |name: &str| {
            let of = known.links().table(app, &known.am, known.database(), name);
            known.links().meet(app, &known.am, &of);
        };
        meet("later");
        wrong.unless(!known.held().lock().is_being_read, "it was read a moment ago");
        by(FOR_A_NEW_ONE + Duration::from_secs(1));
        // It is asked for by an API. (An answer which is found is no reason to look for its table.)
        place.rows("later").await;
        let later = table(known.database(), "", "later");
        let has_it = |held: &Held| held.graph.as_ref().is_some_and(|graph| graph.has(&later)) && !held.is_being_read;
        wrong.unless(known.soon(has_it).await, "it is known");
        let first = place.rows("later").await;
        place.call("orders", plain(K::UpdateById), bson!({ "name": "seen" })).await;
        let next = place.rows("later").await;
        wrong.unless(next.contains("seen"), &format!("the view goes with the orders : {first}, {next}"));
        known.is_quiet().await;
        let read = |known: &Known<'_>| known.held().lock().read.map(|(at, _)| at);
        by(FOR_A_NEW_ONE + Duration::from_secs(1));
        let before = read(&known);
        meet("notes");
        wrong.unless(!known.held().lock().is_being_read, "one which is known is not looked for");
        meet("not_there");
        wrong.unless(known.soon(|held| !held.is_being_read && read_at(held) != before).await, "it was looked for");
        let before = read(&known);
        for _ in 0..20 {
            meet("not_there");
            wrong.unless(!known.held().lock().is_being_read, "it was looked for a moment ago");
        }
        wrong.unless(read(&known) == before, "nothing was read");
        place.close().await;
        wrong.1.dedup();
        wrong.1
    })
    .await;
}

fn read_at(held: &Held) -> Option<Instant> {
    held.read.map(|(at, _)| at)
}

/// Where a statement runs which names no database : where its connection is to, and where statements before it went.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_statement_runs_where_its_connection_is() {
    on_every_server("homes", async |place| {
        let known = Known::of(&place).await;
        let app = &place.shop.app;
        let mut wrong = Wrong(place.server.kind, Vec::new());
        let homes = async || {
            let homes = known.links().homes(app, &known.am, known.database()).await;
            homes.iter().map(|home| home.to_lowercase()).collect::<Vec<_>>()
        };
        let own = known.database().to_lowercase();
        let found = homes().await;
        wrong.unless(found == [own.clone()], &format!("at first : {found:?}"));
        let went = BTreeSet::from(["two".to_owned(), known.database().to_uppercase()]);
        known.links().go(app, &known.am, &went).await;
        let found = homes().await;
        // (A connection to PostgreSQL stays in its database.)
        let expected = if known.kind == Kind::PostgreSql { vec![own] } else { vec![own, "two".to_owned()] };
        wrong.unless(found == expected, &format!("after `USE two` : {found:?}"));
        place.close().await;
        wrong.1
    })
    .await;
}

/// The instances of an account which are on one server are known, by any name of its address, and again once one changes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_the_instances_of_one_server_are_known() {
    on_every_server("together", async |place| {
        let known = Known::of(&place).await;
        let app = &place.shop.app;
        let mut wrong = Wrong(place.server.kind, Vec::new());
        // (The instance of the test for the whole server is one of them.)
        let together = async || known.links().together(app, &known.am).await;
        let names = async || together().await.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>();
        let found = names().await;
        wrong.unless(found == ["sql", "server"], &format!("at first : {found:?}"));
        let more = |name: &str, change: &dyn Fn(&mut Document)| {
            let mut instance = known.am.instance.as_ref().clone();
            instance.extend(doc! { "_id": ObjectId::new(), "name": name });
            change(&mut instance);
            instance
        };
        let port = |text: &str, to: &str| {
            let ports = ["33117", "33118", "55439", "14117", "15117"];
            ports.iter().fold(text.to_owned(), |text, port| text.replace(port, to))
        };
        let reached = known.am.instance.get_str("connectionStringForTesting").expect("where it is").to_owned();
        let named = more("named", &|instance| {
            drop(instance.insert("connectionStringForTesting", reached.replace("127.0.0.1", "localhost")));
        });
        let elsewhere = more("elsewhere", &|instance| {
            drop(instance.insert("connectionStringForTesting", port(&reached, "1")));
        });
        let of_somebody = more("of_somebody", &|instance| drop(instance.insert("user", ObjectId::new())));
        place.shop.store(collection::INSTANCES, vec![named, elsewhere, of_somebody]).await;
        let mut found = names().await;
        found.sort();
        let expected = if port(&reached, "1") == reached {
            // (Another port than the ones of this test.)
            found.clone()
        } else {
            vec!["named".to_owned(), "server".to_owned(), "sql".to_owned()]
        };
        wrong.unless(found == expected, &format!("with one more : {found:?}"));
        let is_there = |(name, at): &(String, At)| at.instance().ends_with(&format!(":{name}"));
        wrong.unless(together().await.iter().all(is_there), "each has its place");
        place.close().await;
        wrong.1
    })
    .await;
}

/// A request can still run while somebody saves its instance, or the secret which says where its server is : it goes by what it
/// knows. The next one goes by what is saved now, whatever the one of before worked out after that.
#[tokio::test]
async fn what_a_request_of_before_knows_of_its_instance_is_not_taken_for_the_next_one() {
    let key = ("am__passDBEncryptDecrypt", crate::testing::DB_KEY);
    let (app, _root) = crate::testing::app_on_store_with("moved_instance", &[key]).await.expect("an application");
    let user = ObjectId::new();
    let store = async |collection: &str, documents: Vec<Document>| {
        let stored = app.meta.database().collection::<Document>(collection);
        stored.delete_many(Document::new()).await.expect("removed");
        stored.insert_many(documents).await.expect("stored");
        app.meta.cache().invalidate(collection);
    };
    let secret = |shop: &str| {
        let keys = doc! { "shop": shop, "other": "postgres://a:b@two:1/of_other" };
        let keys = am_value::json::to_string(&bson::Bson::Document(keys));
        let keys = am_crypto::fixed_iv::encrypt(&keys, crate::testing::DB_KEY).expect("a key of the right length");
        vec![doc! { "user": user, "name": "Default", "isDefault": true, "active": true, "keys": keys }]
    };
    let instance = |name: &str, key: &str| {
        let at = doc! { "user": user, "active": true, "name": name, "type": "POSTGRE_SQL_DB", "connectionString": key };
        doc! { "_id": ObjectId::new() }.into_iter().chain(at).collect::<Document>()
    };
    store(collection::USERS, vec![doc! { "_id": user, "apiPath": "shop", "active": true }]).await;
    store(collection::INSTANCES, vec![instance("shop", "shop"), instance("other", "other")]).await;
    store(collection::SECRETS, secret("postgres://a:b@one:1/first")).await;
    let request = async || {
        let account = app.find_one(collection::USERS, doc! { "_id": user }).await.expect("read").expect("the account");
        let shop = doc! { "name": "shop", "user": user };
        let instance = app.find_one(collection::INSTANCES, shop).await.expect("read").expect("the instance");
        crate::sites::instances::reach(&app, &account, instance, "asked", "").await.expect("reached").0
    };
    let known = async |am: &AmData| {
        let of_table = crate::cache::counters_of_table(&app, am).iter().map(|(_, field)| field.to_string()).collect();
        let homes = app.links.homes(&app, am, "asked").await;
        let together = app.links.together(&app, am).await.iter().map(|(name, _)| name.clone()).collect();
        (app.links.database(&app, am, "asked"), homes, together, of_table)
    };
    let expected = |database: &str, together: &[&str]| {
        let fields: Vec<String> = vec![String::new(), database.to_owned(), format!("{database}:")];
        let together: Vec<String> = together.iter().map(|name| (*name).to_owned()).collect();
        (database.to_owned(), vec![database.to_owned()], together, fields)
    };
    let mut before = request().await;
    for (what, now, together) in [
        ("another secret", "postgres://a:b@two:1/second", &["shop", "other"][..]),
        ("a secret as it was", "postgres://a:b@one:1/first", &["shop"][..]),
    ] {
        store(collection::SECRETS, secret(now)).await;
        let (then, _) = (known(&before).await, known(&before).await);
        let after = request().await;
        let database = now.rsplit('/').next().expect("a database");
        assert_eq!(known(&after).await, expected(database, together), "{what}");
        assert_eq!(known(&before).await, then, "{what} : the one of before still knows what it knew");
        assert_ne!(known(&before).await, known(&after).await, "{what}");
        before = after;
    }
    // The instance reads another entry of the secret from now on.
    store(collection::INSTANCES, vec![instance("shop", "other"), instance("other", "other")]).await;
    known(&before).await;
    assert_eq!(known(&request().await).await, expected("of_other", &["shop", "other"]), "another instance");
}

/// The tables of the database are read where its instance is now, whoever asked for them first.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_request_of_before_has_the_tables_read_where_they_are_now() {
    on_every_server("moved", async |place| {
        let known = Known::of(&place).await;
        let app = &place.shop.app;
        let mut wrong = Wrong(place.server.kind, Vec::new());
        // Nobody answers where its instance was before.
        let mut instance = known.am.instance.as_ref().clone();
        let there = instance.get_str("connectionStringForTesting").expect("where it is").to_owned();
        let ports = ["33117", "33118", "55439", "14117", "15117"];
        let nowhere = ports.iter().fold(there.clone(), |text, port| text.replace(port, "1"));
        if nowhere == there {
            // (Another port than the ones of this test.)
            place.close().await;
            return wrong.1;
        }
        instance.insert("connectionStringForTesting", nowhere);
        let account = Arc::clone(&known.am.common.user);
        let before = crate::sites::instances::reach(app, &account, Arc::new(instance), known.database(), "").await;
        let (before, _) = before.expect("reached");
        known.links().start_anew();
        let graph = known.links().known(app, &before, known.database(), &BTreeSet::new()).await;
        wrong.unless(graph.is_some_and(|graph| graph.has(&table(known.database(), "", "notes"))), "it is read there");
        place.close().await;
        wrong.1
    })
    .await;
}

/// A database which does not answer : who wrote waits a moment and no longer. Once it is known that it can not be read, nobody
/// waits, and it is asked again a minute later.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_write_does_not_wait_for_a_database_which_can_not_be_read() {
    on_every_server("silent", async |place| {
        if place.server.kind != "POSTGRE_SQL_DB" {
            place.close().await;
            return Vec::new();
        }
        let app = &place.shop.app;
        let mut wrong = Wrong(place.server.kind, Vec::new());
        // It takes connections, and says nothing.
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a free port");
        let port = silent.local_addr().expect("an address").port();
        let instance = doc! {
            "_id": ObjectId::new(), "user": place.shop.account, "active": true, "name": "silent", "type": "POSTGRE_SQL_DB",
            "connectionStringForTesting": format!("postgres://nobody:nothing@127.0.0.1:{port}/nowhere"),
        };
        place.shop.store(collection::INSTANCES, vec![instance.clone()]).await;
        let account = app.find_one(collection::USERS, doc! { "_id": place.shop.account }).await.expect("read");
        let account = account.expect("the account");
        let reached = crate::sites::instances::reach(app, &account, Arc::new(instance), "nowhere", "").await;
        let (am, _) = reached.expect("reached");
        let held = app.links.held(Of::new(app.links.place(app, &am), Kind::PostgreSql, "nowhere"));
        let none = BTreeSet::new();
        app.links.wait_as_in_use();
        let begun = Instant::now();
        let graph = app.links.known(app, &am, "nowhere", &none).await;
        let waited = begun.elapsed();
        wrong.unless(graph.is_none(), "nobody can know");
        wrong.unless(waited >= WAIT && waited < LONG / 2, &format!("it waited for {waited:?}"));
        wrong.unless(held.lock().is_being_read, "it is still being read");
        // The server is gone.
        drop(silent);
        let until = Instant::now() + LONG;
        while held.lock().is_being_read && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        wrong.unless(held.lock().failed.is_some(), "it could not be read");
        for _ in 0..3 {
            wrong.unless(app.links.known(app, &am, "nowhere", &none).await.is_none(), "nobody knows");
            wrong.unless(!held.lock().is_being_read, "it is not asked again yet");
        }
        held.lock().failed = Instant::now().checked_sub(RETRY + Duration::from_secs(1));
        wrong.unless(app.links.of(app, &am, "nowhere", &none, true).is_none(), "nobody knows");
        wrong.unless(held.lock().is_being_read, "it is asked again");
        place.close().await;
        wrong.1
    })
    .await;
}

/// As long as nobody knows how the tables of a database hang together, everything which is kept of it goes with each write.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_everything_goes_with_a_write_nobody_can_follow() {
    on_every_server("unknown_reach", async |place| {
        let known = Known::of(&place).await;
        let mut wrong = Wrong(place.server.kind, Vec::new());
        known.is_quiet().await;
        let first = place.rows("totals").await;
        place.run("UPDATE totals SET name = 79").await;
        known.write_a_note("followed").await;
        wrong.unless(place.rows("totals").await == first, "a write which is followed leaves it");
        let held = known.held();
        {
            let mut held = held.lock();
            (held.graph, held.read, held.failed) = (None, None, Some(Instant::now()));
        }
        known.write_a_note("not followed").await;
        let next = place.rows("totals").await;
        wrong.unless(next.contains("79"), &format!("nobody knows what it reaches : {next}"));
        place.close().await;
        wrong.1
    })
    .await;
}

/// Something is kept of a database from now on : what is known of it is read again, unless that was a moment ago. What was kept
/// goes only when something else hangs together.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_is_known_is_renewed_when_something_is_kept() {
    on_every_server("renewed", async |place| {
        let known = Known::of(&place).await;
        let app = &place.shop.app;
        let mut wrong = Wrong(place.server.kind, Vec::new());
        known.is_quiet().await;
        let first = place.rows("totals").await;
        place.run("UPDATE totals SET name = 80").await;
        known.is_quiet().await;
        let none = BTreeSet::new();
        let renew = async || {
            tokio::time::sleep(SOON * 2).await;
            let took = known.held().lock().read.map_or(Duration::ZERO, |(_, took)| took);
            tokio::time::sleep(took).await;
            let before = read_at(&known.held().lock());
            known.links().renew(app, &known.am, known.database(), &none);
            // (Right after that once more : it is being read.)
            known.links().renew(app, &known.am, known.database(), &none);
            known.soon(|held| !held.is_being_read && read_at(held) != before).await
        };
        wrong.unless(renew().await, "it is read again");
        wrong.unless(place.rows("totals").await == first, "nothing changed");
        place.run(known.other_view()).await;
        wrong.unless(renew().await, "and again");
        let next = place.rows("totals").await;
        wrong.unless(next.contains("80"), &format!("a view changed : {next}"));
        place.close().await;
        wrong.1
    })
    .await;
}

/// A server of many tables is left alone longer than it takes to read all of them.
#[test]
fn what_takes_long_to_read_is_read_less_often() {
    let links = Links::default();
    let ago = |time: Duration| Instant::now().checked_sub(time).expect("a computer which runs for longer");
    let quick = Duration::from_millis(5);
    assert!(links.is_fresh((ago(OLD / 2), quick)));
    assert!(!links.is_fresh((ago(OLD + Duration::from_secs(1)), quick)));
    let slow = OLD / PAUSE * 2;
    assert!(links.is_fresh((ago(OLD + Duration::from_secs(1)), slow)), "it took {slow:?}");
    assert!(!links.is_fresh((ago(OLD * 2 + Duration::from_secs(1)), slow)));
    // Many databases, each of which is read quickly.
    links.took.store(micros(slow), std::sync::atomic::Ordering::Relaxed);
    assert!(links.is_fresh((ago(OLD + Duration::from_secs(1)), quick)));
}

/// The databases a process holds something of come from what is asked : there is an end to them.
#[test]
fn a_process_does_not_hold_any_number_of_databases() {
    let links = Links::default();
    let of = |n: usize| Of { place: At::new("account", "instance"), database: format!("db{n}") };
    for n in 0..MOST {
        links.held(of(n));
    }
    assert_eq!(links.held.read().len(), MOST);
    let one = links.held(of(1));
    assert!(Arc::ptr_eq(&one, &links.held(of(1))));
    links.held(of(MOST));
    assert_eq!(links.held.read().len(), 1);
}

/// (For the ones which read a whole server.)
#[test]
fn a_database_of_the_server_itself_is_none_of_the_account() {
    let is = |kind: Kind, name: &str| catalog::is_of_the_server(kind, name);
    assert!(is(Kind::MySql, "mysql") && is(Kind::MariaDb, "information_schema") && !is(Kind::MySql, "shop"));
    assert!(!is(Kind::PostgreSql, "sys") && !is(Kind::MongoDb, "sys"));
}
