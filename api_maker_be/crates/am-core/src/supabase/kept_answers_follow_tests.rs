//! Kept answers and what only the database of a project can tell : a function which puts its statement together, a trigger
//! which runs at the end of the transaction, a table of another server, a mutation of GraphQL, a policy which reads another
//! table, a change somebody made with a tool of his own. The tests need what the ones of `kept_answers_tests.rs` need.

use bson::{Document, doc};

use super::races_tests::{Caller, made, unseen};
use super::tests::{ASHA, Shop};
use super::*;
use crate::cache::gate::Gate;
use crate::instance::kept_sources_tests::Sources;
use crate::request::Internals;

/// Asks for the rows of tables again and again, and says which answers a change took.
struct Asking<'a> {
    shop: &'a Shop,
    secret: Caller<'a>,
    /// What is asked, by whole names.
    asked: Vec<String>,
    /// The tables whose rows are changed behind the back of API Maker, for an old answer to show.
    tables: Vec<String>,
}

impl<'a> Asking<'a> {
    fn new(shop: &'a Shop, asked: &[&str], tables: &[&str]) -> Self {
        let whole = |names: &[&str]| {
            names.iter().map(|name| if name.contains('.') { (*name).to_owned() } else { shop.table(name) }).collect()
        };
        Self { shop, secret: Caller::secret(shop), asked: whole(asked), tables: whole(tables) }
    }

    async fn all(&self) -> Vec<Vec<Document>> {
        let mut answers = Vec::new();
        for table in &self.asked {
            answers.push(self.secret.rows(table).await);
        }
        answers
    }

    /// Changes every row behind the back of API Maker. (Another value each time : what was there before, or what a change writes,
    /// can be one of these.)
    async fn change_unseen(&self) {
        let name = uuid::Uuid::new_v4().simple();
        let changes: Vec<String> =
            self.tables.iter().map(|table| format!("UPDATE {table} SET name = 'unseen {name}'")).collect();
        unseen(self.shop, &changes.join(";\n")).await;
    }

    async fn forget(&self) {
        self.shop.app.answers.remove(&format!("AM:temp:user:{}:*", self.shop.account.to_hex())).await;
    }

    /// The answers a change took, which are what the database holds then. The others are the ones which were kept before.
    async fn gone(&self, says: &str, change: impl Future<Output = ()>) -> Vec<String> {
        self.change_unseen().await;
        self.forget().await;
        let first = self.all().await;
        self.shop.settles().await;
        self.change_unseen().await;
        assert_eq!(self.all().await, first, "{says} : every answer is kept");
        change.await;
        let next = self.all().await;
        self.forget().await;
        let truth = self.all().await;
        let mut gone = Vec::new();
        for ((table, first), (next, truth)) in self.asked.iter().zip(first).zip(next.into_iter().zip(truth)) {
            if next != first {
                assert_eq!(next, truth, "{says} : {table} : neither what was kept nor what is there");
                gone.push(table.trim_start_matches(&format!("{}.", self.shop.schema)).to_owned());
            }
        }
        gone
    }
}

/// A write whose text does not say which tables it writes : PostgreSQL is asked, and only then. What it says, what shows these
/// tables, and what runs at the end of the transaction goes. The rest stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_only_the_database_can_tell_is_followed_too() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_told").await else { return };
    let s = shop.schema.as_str();
    let address = url::Url::parse(&shop.context.db_url).expect("an address");
    let password = address.password().unwrap_or_default();
    // (The server as it finds itself : at the address it is asked at, where it wants a password.)
    let found = shop.context.sql("SELECT host(inet_server_addr()), inet_server_port()", &[]).await.expect("an address");
    let [Some(host), Some(port)] = found.rows[0].as_slice() else { panic!("{:?}", found.rows) };
    let script = format!(
        "CREATE TABLE {s}.sources (id int PRIMARY KEY, name text, goes_to text);
         CREATE TABLE {s}.first (id int GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name text);
         CREATE TABLE {s}.second (id int GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name text);
         CREATE TABLE {s}.apart (id int PRIMARY KEY, name text);
         CREATE TABLE {s}.waits (id int PRIMARY KEY, name text);
         CREATE TABLE {s}.waits_long (id int PRIMARY KEY, name text, goes_to text);
         CREATE TABLE {s}.there (id int PRIMARY KEY, name text);
         CREATE TABLE {s}.tallied (id int PRIMARY KEY, name text);
         CREATE VIEW {s}.all_first AS SELECT id, name FROM {s}.first;
         CREATE FUNCTION {s}.seconds() RETURNS SETOF {s}.second LANGUAGE plpgsql STABLE AS
           $$ BEGIN RETURN QUERY SELECT * FROM {s}.second; END $$;
         CREATE VIEW {s}.of_a_function AS SELECT id, name FROM {s}.seconds();
         CREATE FUNCTION {s}.put() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER AS
           $$ BEGIN EXECUTE format('INSERT INTO {s}.%I (name) VALUES ($1)', NEW.goes_to) USING NEW.name; RETURN NULL; END $$;
         CREATE TRIGGER put AFTER INSERT ON {s}.sources FOR EACH ROW EXECUTE FUNCTION {s}.put();
         CREATE CONSTRAINT TRIGGER put_later AFTER INSERT ON {s}.waits_long DEFERRABLE INITIALLY DEFERRED
           FOR EACH ROW EXECUTE FUNCTION {s}.put();
         CREATE FUNCTION {s}.copy_later() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER AS
           $$ BEGIN INSERT INTO {s}.second (name) VALUES (NEW.name); RETURN NULL; END $$;
         CREATE CONSTRAINT TRIGGER copy_later AFTER INSERT ON {s}.waits DEFERRABLE INITIALLY DEFERRED
           FOR EACH ROW EXECUTE FUNCTION {s}.copy_later();
         CREATE FUNCTION {s}.tally() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER AS
           $$ BEGIN INSERT INTO {s}.second (name) VALUES ('tallied'); RETURN NULL; END $$;
         CREATE TRIGGER tally AFTER UPDATE ON {s}.tallied FOR EACH STATEMENT EXECUTE FUNCTION {s}.tally();
         CREATE FUNCTION {s}.empties(what text) RETURNS void LANGUAGE plpgsql SECURITY DEFINER AS
           $$ BEGIN EXECUTE format('TRUNCATE {s}.%I', what); END $$;
         CREATE FUNCTION {s}.renames(what text) RETURNS void LANGUAGE plpgsql SECURITY DEFINER AS
           $$ BEGIN EXECUTE format('UPDATE {s}.%I SET name = ''new''', what); END $$;
         CREATE FUNCTION {s}.looks(what text) RETURNS bigint LANGUAGE plpgsql STABLE AS
           $$ DECLARE found bigint; BEGIN EXECUTE format('SELECT count(*) FROM {s}.%I', what) INTO found; RETURN found; END $$;
         CREATE FUNCTION {s}.makes(what text) RETURNS void LANGUAGE plpgsql SECURITY DEFINER AS
           $$ BEGIN EXECUTE format('CREATE TABLE {s}.%I (id int PRIMARY KEY, name text)', what); END $$;
         CREATE FUNCTION {s}.runs(what text) RETURNS void LANGUAGE plpgsql SECURITY DEFINER AS $$ BEGIN EXECUTE what; END $$;
         INSERT INTO {s}.first (name) VALUES ('one');
         INSERT INTO {s}.second (name) VALUES ('one');
         INSERT INTO {s}.apart VALUES (1, 'one');
         INSERT INTO {s}.there VALUES (1, 'one');
         CREATE EXTENSION IF NOT EXISTS postgres_fdw;
         CREATE SERVER {s}_there FOREIGN DATA WRAPPER postgres_fdw OPTIONS (host '{host}', port '{port}', dbname 'postgres');
         CREATE USER MAPPING FOR PUBLIC SERVER {s}_there OPTIONS (user 'postgres', password '{password}');
         CREATE FOREIGN TABLE {s}.elsewhere (id int, name text) SERVER {s}_there OPTIONS (schema_name '{s}', table_name 'there');
         GRANT ALL ON ALL TABLES IN SCHEMA {s} TO authenticated, service_role"
    );
    made(&shop, &script).await;
    shop.keep_everything().await;
    let asked = ["first", "all_first", "second", "of_a_function", "apart", "elsewhere"];
    let asking = Asking::new(&shop, &asked, &["first", "second", "apart", "there"]);
    asking.all().await;
    shop.is_known().await;
    let everything = asked.as_slice();
    // A request : its method, its target and its body. Then its status, what it wrote of the tables which are asked for, and how
    // many of its transactions wrote something.
    type Write<'a> = (&'static str, &'static str, &'static str, u16, &'a [&'static str], usize);
    #[rustfmt::skip]
    let writes: [Write<'_>; 17] = [
        // What its trigger writes a column says.
        ("POST", "sources", r#"{"id":NUMBER,"name":"new","goes_to":"first"}"#, 201, &["first", "all_first"], 1),
        ("POST", "sources", r#"{"id":NUMBER,"name":"new","goes_to":"second"}"#, 201, &["second", "of_a_function"], 1),
        // It runs for no row.
        ("PATCH", "sources?id=eq.99", r#"{"name":"nobody"}"#, 204, &[], 0),
        // This one runs for the statement, though it changes no row.
        ("PATCH", "tallied?id=eq.99", r#"{"name":"nobody"}"#, 204, &["second", "of_a_function"], 0),
        // What runs at the end of the transaction : its text says what it writes, or nobody can tell.
        ("POST", "waits", r#"{"id":NUMBER,"name":"new"}"#, 201, &["second", "of_a_function"], 0),
        ("POST", "waits_long", r#"{"id":NUMBER,"name":"new","goes_to":"first"}"#, 201, everything, 1),
        ("POST", "rpc/renames", r#"{"what":"first"}"#, 204, &["first", "all_first"], 1),
        ("POST", "rpc/renames", r#"{"what":"apart"}"#, 204, &["apart"], 1),
        ("POST", "rpc/empties", r#"{"what":"second"}"#, 204, &["second", "of_a_function"], 1),
        // A table of another server : how many rows of it were written nobody counts. (The last row is the one of the test.)
        ("POST", "rpc/renames", r#"{"what":"elsewhere"}"#, 204, &["elsewhere"], 1),
        ("PATCH", "elsewhere?id=eq.1", r#"{"name":"newer"}"#, 204, &["elsewhere"], 0),
        // PostgreSQL lets it write nothing, whatever its text says.
        ("POST", "rpc/looks", r#"{"what":"first"}"#, 200, &[], 0),
        ("PATCH", "apart?id=eq.1", r#"{"name":"newer"}"#, 204, &["apart"], 0),
        // It makes a table : from then on the tables can hang together in another way.
        ("POST", "rpc/makes", r#"{"what":"fresh_NUMBER"}"#, 204, everything, 0),
        // It runs what it is given.
        ("POST", "rpc/runs", r#"{"what":"CREATE TABLE SCHEMA.new_NUMBER (id int)"}"#, 204, everything, 1),
        ("POST", "rpc/runs", r#"{"what":"UPDATE SCHEMA.first SET name = 'new'"}"#, 204, &["first", "all_first"], 1),
        ("POST", "rpc/renames", r#"{"what":"sources"}"#, 204, &[], 1),
    ];
    let mut wrong = Vec::new();
    let mut number = 0;
    for (method, target, body, status, wanted, counts) in writes {
        let mut found = (Vec::new(), 0);
        // (Everything goes when anybody makes a table in the database meanwhile, and the tests beside this one do.)
        for _ in 0..10 {
            number += 1;
            let body = body.replace("NUMBER", &number.to_string()).replace("SCHEMA", s);
            let says = format!("{method} {target} {body}");
            let mut transactions = (0, 0);
            let gone = asking.gone(&says, async {
                let write = async {
                    let reply = shop.rest(method, target, None, &body).await;
                    assert_eq!(reply.status, status, "{says} : {}", String::from_utf8_lossy(&reply.body));
                };
                transactions = Box::pin(shop.counted_by(write)).await;
            });
            let gone = Box::pin(gone).await;
            // (A foreign table is taken as written with each transaction which is counted.)
            let is_told = |table: &String| table != "elsewhere" || wanted.contains(&"elsewhere");
            found = (gone.into_iter().filter(is_told).collect(), transactions.1);
            let empty = format!("INSERT INTO {s}.second (name) SELECT 'one' WHERE NOT EXISTS (SELECT FROM {s}.second)");
            unseen(&shop, &empty).await;
            shop.is_known().await;
            if found.0 == wanted && found.1 == counts {
                break;
            }
        }
        if found.0 != wanted || found.1 != counts {
            wrong.push(format!("{method} {target} {body} : {found:?}, wanted {wanted:?} and {counts}"));
        }
    }
    unseen(&shop, &format!("DROP SERVER {s}_there CASCADE")).await;
    shop.close().await;
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The users which were read for tokens are read again once an endpoint reaches the table they were read from : by a trigger,
/// with a row it refers to, through a view. It is the same when no answer is kept of any table.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_users_of_tokens_are_read_again_once_an_endpoint_reaches_their_table() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_own_tables").await else { return };
    let s = shop.schema.as_str();
    let script = format!(
        "CREATE VIEW {s}.people AS SELECT id, name FROM {s}.contacts;
         CREATE FUNCTION {s}.renames(what text) RETURNS void LANGUAGE plpgsql SECURITY DEFINER AS
           $$ BEGIN EXECUTE format('UPDATE {s}.%I SET name = ''new'' WHERE id = 2', what); END $$"
    );
    made(&shop, &script).await;
    shop.keep_everything().await;
    let all = ["log", "tasks", "people"].map(|table| shop.table(table));
    let app = &shop.app;
    let sources = Sources::of(app, shop.account, "supabase", "postgres", &all.each_ref().map(String::as_str)).await;
    #[rustfmt::skip]
    let writes: [(&str, &str, &str, &[&str]); 9] = [
        ("POST", "contacts", r#"{"id":NUMBER,"name":"new"}"#, &["log", "people"]),
        ("PATCH", "contacts?id=eq.2", r#"{"name":"new"}"#, &["people"]),
        // (No row goes, and nothing runs for none.)
        ("DELETE", "tasks?id=eq.NUMBER", "", &[]),
        ("DELETE", "contacts?id=eq.2", "", &["tasks", "people"]),
        ("POST", "tasks", r#"{"id":NUMBER,"contact_id":1}"#, &["tasks"]),
        ("POST", "rpc/empty_log", "{}", &["log"]),
        ("POST", "rpc/count_notes", "{}", &[]),
        // (PostgreSQL is asked what it wrote.)
        ("POST", "rpc/renames", r#"{"what":"contacts"}"#, &["people"]),
        ("PATCH", "notes?id=eq.1", r#"{"body":"new"}"#, &[]),
    ];
    let mut wrong = Vec::new();
    let mut number = 10;
    for keeps_answers in [true, false] {
        if !keeps_answers {
            let settings = app.meta.database().collection::<Document>(collection::INSTANCE_API_SETTINGS);
            settings.delete_many(doc! { "user": shop.account }).await.expect("removed");
            app.meta.cache().invalidate(collection::INSTANCE_API_SETTINGS);
            // (It is known that nobody asks for any table : what is read from one is told all the same.)
            app.answers.go_by_what_is_known_for(Duration::from_secs(3));
        }
        let write = async || drop(shop.rest("PATCH", "notes?id=eq.1", None, r#"{"body":"new"}"#).await);
        for (method, target, body, wanted) in writes {
            let mut gone: Vec<String> = Vec::new();
            // (Everything goes when anybody makes a table in the database meanwhile, and the tests beside this one do.)
            for _ in 0..10 {
                let there = format!(
                    "INSERT INTO {s}.contacts (id, name) VALUES (2, 'of Ravi') ON CONFLICT (id) DO NOTHING;
                     INSERT INTO {s}.tasks VALUES (2, 2) ON CONFLICT (id) DO NOTHING"
                );
                unseen(&shop, &there).await;
                sources.settle(write).await;
                sources.read().await;
                number += 1;
                let [target, body] = [target, body].map(|text| text.replace("NUMBER", &number.to_string()));
                let reply = shop.rest(method, &target, None, &body).await;
                let said = String::from_utf8_lossy(&reply.body);
                assert!(reply.status < 300, "{method} {target} {body} : {said}");
                // (By their names without the schema.)
                let named = |table: &str| table.rsplit('.').next().unwrap_or_default().to_owned();
                gone = sources.gone().await.into_iter().map(named).collect();
                if gone == wanted {
                    break;
                }
            }
            if gone != wanted {
                wrong.push(format!("{method} {target} {body}, answers are kept : {keeps_answers} : {gone:?}"));
            }
        }
    }
    shop.close().await;
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Who may see a row can depend on another table (a policy of row level security, a function it calls, a policy of the table
/// that one reads) : the answer of a user goes with a write of it, whichever API makes it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_goes_with_the_tables_a_policy_reads() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_policies").await else { return };
    let s = shop.schema.as_str();
    let script = format!(
        "CREATE TABLE {s}.teams (id int PRIMARY KEY, name text);
         CREATE TABLE {s}.members (id int PRIMARY KEY, team_id int, who uuid, name text);
         CREATE TABLE {s}.papers (id int PRIMARY KEY, name text, team_id int);
         CREATE TABLE {s}.drafts (id int PRIMARY KEY, name text, team_id int);
         ALTER TABLE {s}.papers ENABLE ROW LEVEL SECURITY;
         ALTER TABLE {s}.drafts ENABLE ROW LEVEL SECURITY;
         ALTER TABLE {s}.members ENABLE ROW LEVEL SECURITY;
         CREATE POLICY own ON {s}.members TO authenticated
           USING (who = auth.uid() AND EXISTS (SELECT FROM {s}.teams t WHERE t.id = team_id AND t.name <> 'closed'));
         CREATE POLICY of_the_team ON {s}.papers TO authenticated
           USING (EXISTS (SELECT FROM {s}.members m WHERE m.team_id = papers.team_id));
         CREATE FUNCTION {s}.is_member(team int) RETURNS boolean LANGUAGE sql STABLE SECURITY DEFINER AS
           $$ SELECT EXISTS (SELECT FROM {s}.members m WHERE m.team_id = team AND m.who = auth.uid()) $$;
         CREATE POLICY of_the_team ON {s}.drafts TO authenticated USING ({s}.is_member(team_id));
         INSERT INTO {s}.teams VALUES (1, 'open'), (2, 'open');
         INSERT INTO {s}.members VALUES (1, 1, '{ASHA}', 'Asha');
         INSERT INTO {s}.papers VALUES (1, 'of one', 1), (2, 'of two', 2);
         INSERT INTO {s}.drafts VALUES (1, 'of one', 1), (2, 'of two', 2);
         GRANT ALL ON ALL TABLES IN SCHEMA {s} TO authenticated, service_role"
    );
    made(&shop, &script).await;
    shop.keep_everything().await;
    let (asha, secret) = (Caller::user(&shop, ASHA), Caller::secret(&shop));
    let names = async |table: &str| -> Vec<String> {
        let rows = asha.rows(&shop.table(table)).await;
        rows.iter().map(|row| row.get_str("name").expect("a name").to_owned()).collect()
    };
    let both = async || (names("papers").await, names("drafts").await);
    let one = || vec!["of one".to_owned()];
    let two = || vec!["of one".to_owned(), "of two".to_owned()];
    assert_eq!(both().await, (one(), one()));
    shop.is_known().await;
    let rest = async |method: &str, target: &str, body: &str| {
        let reply = shop.rest(method, target, None, body).await;
        assert!(reply.status < 300, "{method} {target} : {}", String::from_utf8_lossy(&reply.body));
    };
    let members = format!(r#"{{"id":2,"team_id":2,"who":"{ASHA}","name":"Asha"}}"#);
    // She joins the other team, and leaves it.
    rest("POST", "members", &members).await;
    assert_eq!(both().await, (two(), two()), "somebody joined");
    let of_two = doc! { "find": { "id": 2 } };
    let removal = crate::consts::InstanceApiKind::QueryDelete;
    secret.of_table(&shop.table("members"), false, removal, Document::new(), of_two.into()).await;
    assert_eq!(both().await, (one(), one()), "and left, by an API of API Maker");
    // (The function sees every member : no policy is asked for its owner.)
    rest("PATCH", "teams?id=eq.1", r#"{"name":"closed"}"#).await;
    assert_eq!(both().await, (Vec::new(), one()), "her team was closed");
    let sql = format!("UPDATE {s}.teams SET name = 'open'");
    shop.context.sql(&sql, &[]).await.expect("written");
    assert_eq!(both().await, (one(), one()), "and opened again, by a statement of the engine");
    // Nothing of that has to do with the notes.
    let kept = both().await;
    unseen(&shop, &format!("DELETE FROM {s}.members")).await;
    rest("PATCH", "notes?id=eq.1", r#"{"body":"new"}"#).await;
    assert_eq!(both().await, kept, "a write of another table");
    // The policy itself is another one.
    let closed = format!("DROP POLICY of_the_team ON {s}.papers; DROP POLICY of_the_team ON {s}.drafts");
    shop.context.sql_script(&closed).await.expect("dropped");
    assert_eq!(both().await, (Vec::new(), Vec::new()), "no policy lets her see one");
    shop.close().await;
}

/// GraphQL : a mutation writes what no text says, a query writes nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_mutation_of_graphql_drops_what_it_wrote_and_a_query_nothing() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_graphql").await else { return };
    shop.context.turn_on_extension("pg_graphql").await.expect("GraphQL");
    // (It looks for the tables in `public`.)
    let (written, other) = (format!("{}_written", shop.schema), format!("{}_other", shop.schema));
    let tables = [&written, &other];
    let script: Vec<String> = tables
        .iter()
        .map(|table| {
            format!(
                "CREATE TABLE public.{table} (id int PRIMARY KEY, name text);
                 INSERT INTO public.{table} VALUES (1, 'one');
                 GRANT ALL ON public.{table} TO service_role"
            )
        })
        .collect();
    made(&shop, &script.join(";\n")).await;
    shop.keep_everything().await;
    let names = tables.map(|table| format!("public.{table}"));
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let asking = Asking::new(&shop, &names, &names);
    asking.all().await;
    shop.is_known().await;
    let query = async |text: &str| {
        // (The catalog of a table another test drops at that moment fails a query of pg_graphql.)
        for _ in 0..20 {
            let asked = super::super::graphql::as_rpc(&super::super::Asked {
                method: "POST".to_owned(),
                path: super::super::graphql::PATH.to_owned(),
                query: String::new(),
                headers: vec![
                    ("apikey".to_owned(), shop.context.keys.service_role_key.clone()),
                    ("content-type".to_owned(), "application/json".to_owned()),
                ],
                body: serde_json::json!({ "query": text }).to_string().into(),
                remote: std::net::IpAddr::from([127, 0, 0, 1]),
            });
            let reply = super::super::rest::handle(&shop.context, &asked, chrono::Utc::now().timestamp()).await;
            let said = String::from_utf8_lossy(&reply.body).into_owned();
            if said.contains("\\\" does not exist") || said.contains("Error while loading schema") {
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                continue;
            }
            assert!(reply.status == 200 && !said.contains("errors"), "{text} : {said}");
            return;
        }
        panic!("{text} : the catalog is another each time");
    };
    let rename = format!(
        r#"mutation {{ update{written}Collection(set: {{ name: "new" }}, filter: {{ id: {{ eq: 1 }} }}) {{ affectedCount }} }}"#
    );
    let read = format!("{{ {written}Collection {{ edges {{ node {{ name }} }} }} }}");
    let mut counted = (0, 0);
    let wanted = [format!("public.{written}")];
    let mut gone = Vec::new();
    // (Everything goes when anybody makes a table in the database meanwhile, and the tests beside this one do.)
    for _ in 0..10 {
        let mutation = async { counted = Box::pin(shop.counted_by(query(&rename))).await };
        gone = Box::pin(asking.gone("a mutation", mutation)).await;
        if gone == wanted {
            break;
        }
        shop.is_known().await;
    }
    assert_eq!(gone, wanted);
    assert_eq!(counted.1, counted.0, "PostgreSQL is asked what was written");
    for _ in 0..10 {
        let query = async { counted = Box::pin(shop.counted_by(query(&read))).await };
        gone = Box::pin(asking.gone("a query", query)).await;
        if gone.is_empty() {
            break;
        }
        shop.is_known().await;
    }
    assert!(gone.is_empty(), "{gone:?}");
    assert_eq!(counted.1, 0, "nobody asks what a query wrote");
    // (The tables stay : one which goes fails the queries of the tests beside this one.)
    let schema = shop.schema.clone();
    unseen(&shop, &format!("TRUNCATE public.{schema}_written, public.{schema}_other")).await;
    shop.close().await;
}

/// Somebody changes the tables with a tool of his own, and the database says so (`NOTIFY pgrst`) : what was kept goes, and
/// what is written next is followed as the tables hang together from then on. Another notice changes nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_made_with_another_tool_is_known_once_the_database_says_so() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_notices").await else { return };
    let s = shop.schema.as_str();
    made(&shop, &format!("GRANT ALL ON ALL TABLES IN SCHEMA {s} TO service_role")).await;
    shop.keep_everything().await;
    super::super::notices::listen(&shop.context);
    let secret = Caller::secret(&shop);
    let rows = async |table: &str| secret.rows(&shop.table(table)).await;
    let first = (rows("notes").await, rows("log").await);
    shop.is_known().await;
    // (The listener is there once it hears.)
    let heard = async |says: &str, table: &str, first: &Vec<Document>| {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while std::time::Instant::now() < until {
            unseen(&shop, &format!("NOTIFY pgrst, '{says}'")).await;
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            if rows(table).await != *first {
                return true;
            }
        }
        false
    };
    // A trigger nobody told of : a note is written into the log too.
    unseen(
        &shop,
        &format!(
            "CREATE FUNCTION {s}.note_it() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER AS
               $$ BEGIN INSERT INTO {s}.log (what) VALUES (NEW.body); RETURN NULL; END $$;
             CREATE TRIGGER note_it AFTER UPDATE ON {s}.notes FOR EACH ROW EXECUTE FUNCTION {s}.note_it();
             UPDATE {s}.notes SET body = 'unseen'"
        ),
    )
    .await;
    assert!(heard("reload schema", "log", &first.1).await, "the log is asked anew");
    assert_ne!(rows("notes").await, first.0);
    shop.is_known().await;
    let log = rows("log").await;
    let reply = shop.rest("PATCH", "notes?id=eq.1", None, r#"{"body":"seen"}"#).await;
    assert_eq!(reply.status, 204);
    assert_eq!(rows("log").await.len(), log.len() + 1, "what the new trigger wrote");
    // The settings of the endpoints say nothing of the tables. (Every change of a table says something, the ones of the tests
    // beside this one too.)
    let mut is_kept = false;
    for number in 0..20 {
        let kept = rows("notes").await;
        shop.settles().await;
        unseen(&shop, &format!("UPDATE {s}.notes SET body = 'unseen {number}'; NOTIFY pgrst, 'reload config'")).await;
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        is_kept = rows("notes").await == kept;
        if is_kept {
            break;
        }
    }
    assert!(is_kept, "`reload config`");
    shop.close().await;
}

/// The answers of a table are kept from a moment on when a transaction which writes it has begun already : it takes them with
/// it all the same.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_kept_once_a_transaction_began_goes_with_it_too() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_meanwhile").await else { return };
    let notes = shop.table("notes");
    shop.keep_nothing().await;
    let update = format!("UPDATE {notes} SET body = 'new'");
    assert_eq!(shop.are_worked_out().await, (true, false));
    let watch = watch(&shop.context, vec![&update]).await.expect("a server");
    assert!(watch.at_places.is_none(), "nothing is kept");
    shop.keep_everything().await;
    let secret = Caller::secret(&shop);
    let first = secret.rows(&notes).await;
    shop.settles().await;
    unseen(&shop, &update).await;
    assert_eq!(secret.rows(&notes).await, first, "kept");
    watch.tell(true).await;
    assert_ne!(secret.rows(&notes).await, first, "what the transaction wrote");
    shop.close().await;
}

/// As long as the account of a project keeps nothing, a transaction of an endpoint asks whether that is still so, and no more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_is_worked_out_for_an_account_which_keeps_nothing() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_nothing").await else { return };
    let cache = shop.app.meta.cache();
    let notes = shop.table("notes");
    let update = format!("UPDATE {notes} SET body = 'new'");
    let writes = async |body: &str| {
        let body = format!(r#"{{"body":"{body}"}}"#);
        assert_eq!(shop.rest("PATCH", "notes?id=eq.1", None, &body).await.status, 204);
    };
    assert_eq!(shop.are_worked_out().await, (true, true), "the answers of the tables are kept");
    shop.keep_nothing().await;
    assert_eq!(shop.are_worked_out().await, (true, false), "nobody knew that, now it is known");
    writes("one").await;
    assert_eq!(shop.are_worked_out().await, (false, false), "a write changes nothing of it");
    // Whatever it follows from can say another thing once it changed.
    for collection in written::READ_FROM {
        cache.invalidate(collection);
        assert_eq!(shop.are_worked_out().await, (true, false), "{collection}");
    }
    shop.context.kept_answers.clear();
    assert_eq!(shop.are_worked_out().await, (true, false), "where the database is");
    cache.invalidate(collection::DEPLOYMENT_HOOKS);
    assert_eq!(shop.are_worked_out().await, (false, false), "it does not follow from these");
    // The changes of the other processes can not be heard : what was found may be old.
    cache.set_enabled(false);
    assert_eq!(shop.are_worked_out().await, (true, true));
    cache.set_enabled(true);
    assert_eq!(shop.are_worked_out().await, (true, false));
    // Something is kept from a moment on : it goes with the next write.
    shop.keep_everything().await;
    let secret = Caller::secret(&shop);
    let first = secret.rows(&notes).await;
    shop.settles().await;
    unseen(&shop, &update).await;
    assert_eq!(secret.rows(&notes).await, first, "kept");
    writes("two").await;
    assert_ne!(secret.rows(&notes).await, first);
    assert_eq!(shop.are_worked_out().await, (true, true));
    shop.close().await;
}

/// The endpoints send the same statements again and again : what they make old is worked out once in a while, and anew when
/// anything it follows from is another.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_was_found_for_a_statement_is_good_for_a_moment() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_remembered").await else { return };
    let cache = shop.app.meta.cache();
    let update = format!("UPDATE {} SET body = 'new'", shop.table("notes"));
    // (How the tables hang together is read beside the requests, and again once something changed : nothing of a statement is
    // remembered before that is known.)
    let is_remembered = async || {
        let begins = Instant::now();
        while shop.is_worked_out(&update).await {
            assert!(begins.elapsed() < Duration::from_secs(30), "it is remembered");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    is_remembered().await;
    assert_eq!(shop.are_worked_out().await, (true, true), "other statements");
    for collection in written::READ_FROM {
        cache.invalidate(collection);
        assert!(shop.is_worked_out(&update).await, "{collection}");
        is_remembered().await;
    }
    shop.context.kept_answers.clear();
    assert!(shop.is_worked_out(&update).await, "where the database is");
    is_remembered().await;
    // Nobody knows how the tables hang together : it is asked each time until it is known.
    shop.app.links.start_anew();
    assert_eq!((shop.is_worked_out(&update).await, shop.is_worked_out(&update).await), (true, true));
    is_remembered().await;
    // What is due by the time alone.
    tokio::time::sleep(SOON).await;
    assert!(shop.is_worked_out(&update).await, "a second later");
    is_remembered().await;
    // The changes of the other processes can not be heard : what was found may be old.
    cache.set_enabled(false);
    assert_eq!((shop.is_worked_out(&update).await, shop.is_worked_out(&update).await), (true, true));
    cache.set_enabled(true);
    is_remembered().await;
    shop.close().await;
}

/// A write of an endpoint goes to Redis once when somebody can have an answer which is old by it, and else not at all.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_write_of_an_endpoint_goes_to_redis_only_for_what_can_be_old() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(redis) = crate::supabase::test_services::redis() else { return };
    let gate = Gate::to(&redis, "AM:temp:user:nobody").await;
    let nodes = gate.as_a_variable();
    let more = [("am__redisExternal", nodes.as_str())];
    let Some(shop) = Shop::open_with("kept_rest_trips", &more).await else { return };
    let s = shop.schema.as_str();
    let script = format!(
        "CREATE TABLE {s}.apart (id int PRIMARY KEY, body text);
         INSERT INTO {s}.apart VALUES (1, 'one');
         GRANT ALL ON {s}.apart TO service_role"
    );
    made(&shop, &script).await;
    let mut of_apart = shop.settings(&shop.table("apart"));
    of_apart.insert("enableCaching", false);
    shop.store(collection::INSTANCE_API_SETTINGS, vec![of_apart]).await;
    shop.is_known().await;
    shop.app.answers.go_by_what_is_known_for(Duration::from_secs(3));
    let secret = Caller::secret(&shop);
    let (notes, apart) = (shop.table("notes"), shop.table("apart"));
    let ask = async |what: &str| {
        let (method, target, body) = match what {
            "the answers of the notes" => return drop(secret.rows(&notes).await),
            "the answers of what is not kept" => return drop(secret.rows(&apart).await),
            "a note is written" => ("PATCH", "notes?id=eq.1", r#"{"body":"new"}"#),
            "no note is written" => ("PATCH", "notes?id=eq.99", r#"{"body":"new"}"#),
            "the notes are read" => ("GET", "notes", ""),
            "a function reads the notes" => ("POST", "rpc/count_notes", "{}"),
            "what is not kept is written" => ("PATCH", "apart?id=eq.1", r#"{"body":"new"}"#),
            other => panic!("{other}"),
        };
        let reply = shop.rest(method, target, None, body).await;
        assert!(reply.status < 300, "{what} : {} : {}", reply.status, String::from_utf8_lossy(&reply.body));
        shop.app.background.wait_for_all().await;
    };
    // (Which tables somebody asks for is read again now and then, beside a write.)
    let trips_of = async |what: &str| {
        let (mut trips, ()) = Box::pin(gate.trips_of(ask(what))).await;
        trips.retain(|commands| commands.iter().any(|command| command != "HGET"));
        trips
    };
    let begins = Instant::now();
    while !trips_of("what is not kept is written").await.is_empty() {
        assert!(begins.elapsed() < Duration::from_secs(30), "it is known who asks for which tables");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let requests: [(&str, usize); 13] = [
        ("the answers of the notes", 2),
        ("the answers of the notes", 1),
        ("the notes are read", 0),
        ("no note is written", 0),
        ("a function reads the notes", 0),
        ("what is not kept is written", 0),
        ("the answers of the notes", 1),
        ("a note is written", 1),
        ("the answers of the notes", 2),
        ("a note is written", 1),
        ("the answers of what is not kept", 0),
        ("what is not kept is written", 0),
        ("what is not kept is written", 0),
    ];
    let mut wrong = Vec::new();
    // (Everything goes when anybody makes a table in the database meanwhile, and the tests beside this one do.)
    for _ in 0..10 {
        wrong.clear();
        shop.is_known().await;
        ask("a note is written").await;
        for (n, (what, wanted)) in requests.into_iter().enumerate() {
            let trips = trips_of(what).await;
            if trips.len() != wanted {
                wrong.push(format!("{n} : {what} : {trips:?}, not {wanted}"));
            }
        }
        if wrong.is_empty() {
            break;
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");

    shop.close().await;
}

/// Without a Redis no answer is kept : nothing is looked for, and PostgreSQL is not asked which rows a function wrote.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn where_no_answer_can_be_kept_nothing_is_looked_for() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    for (name, nodes, can_keep) in [("kept_no_redis", Some("{ nodes: [] }"), false), ("kept_with_redis", None, true)] {
        let more: Vec<(&str, &str)> = nodes.map(|nodes| ("am__redisExternal", nodes)).into_iter().collect();
        let Some(shop) = Shop::open_with(name, &more).await else { return };
        shop.keep_everything().await;
        let s = shop.schema.as_str();
        let script = format!(
            "CREATE FUNCTION {s}.empties(what text) RETURNS void LANGUAGE plpgsql SECURITY DEFINER AS
               $$ BEGIN EXECUTE format('TRUNCATE {s}.%I', what); END $$;
             GRANT EXECUTE ON FUNCTION {s}.empties TO service_role"
        );
        made(&shop, &script).await;
        shop.is_known().await;
        assert_eq!(State::of(&shop.app, &shop.context).can_keep, can_keep, "{name}");
        let update = format!("UPDATE {} SET body = 'new'", shop.table("notes"));
        let watch = watch(&shop.context, vec![&update]).await.expect("a server");
        assert_eq!(watch.at_places.is_some(), can_keep, "{name}");
        // (How the tables hang together is read again when a test beside this one makes one.)
        let mut counted = (0, 0);
        for _ in 0..10 {
            shop.is_known().await;
            let call = shop.rest("POST", "rpc/empties", None, r#"{"what":"log"}"#);
            counted = Box::pin(shop.counted_by(async { assert_eq!(call.await.status, 204, "{name}") })).await;
            if counted == (1, usize::from(can_keep)) {
                break;
            }
        }
        assert_eq!(counted, (1, usize::from(can_keep)), "{name}");
        shop.close().await;
    }
}

/// The account gets an instance which reaches the database of the project while somebody looks where that is : what was found
/// before it says nothing of what is there from then on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_instance_which_is_made_while_one_looks_is_found() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_instance_meanwhile").await else { return };
    shop.keep_everything().await;
    let notes = shop.table("notes");
    let update = format!("UPDATE {notes} SET body = 'new'");
    let (app, account) = (Arc::clone(&shop.app), shop.account);
    let is_there = move |active: bool| {
        let app = Arc::clone(&app);
        async move {
            let stored = app.meta.database().collection::<Document>(collection::INSTANCES);
            let changed = doc! { "$set": { "active": active } };
            stored.update_many(doc! { "user": account }, changed).await.expect("changed");
            app.meta.cache().invalidate(collection::INSTANCES);
        }
    };
    is_there(false).await;
    assert_eq!(shop.are_worked_out().await, (true, false), "no API of the account reaches the database");
    shop.app.meta.cache().invalidate(collection::INSTANCES);
    shop.once_the_places_were_read(is_there(true));
    assert_eq!((shop.is_worked_out(&update).await, shop.is_worked_out(&update).await), (true, true));
    let secret = Caller::secret(&shop);
    let first = secret.rows(&notes).await;
    let reply = shop.rest("PATCH", "notes?id=eq.1", None, r#"{"body":"seen"}"#).await;
    assert_eq!(reply.status, 204);
    assert_ne!(secret.rows(&notes).await, first);
    shop.close().await;
}

/// What PostgreSQL counted for a transaction is what it wrote, also when the settings changed since it began and its statement is
/// looked at once more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_was_counted_counts_when_the_statement_is_looked_at_again() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_counted").await else { return };
    let s = shop.schema.as_str();
    let script = format!(
        "CREATE TABLE {s}.first (id int PRIMARY KEY, name text);
         CREATE TABLE {s}.second (id int PRIMARY KEY, name text);
         CREATE FUNCTION {s}.renames(what text) RETURNS void LANGUAGE plpgsql SECURITY DEFINER AS
           $$ BEGIN EXECUTE format('UPDATE {s}.%I SET name = ''new''', what); END $$;
         INSERT INTO {s}.first VALUES (1, 'one');
         INSERT INTO {s}.second VALUES (1, 'one');
         GRANT ALL ON ALL TABLES IN SCHEMA {s} TO authenticated, service_role"
    );
    made(&shop, &script).await;
    shop.keep_everything().await;
    let asking = Asking::new(&shop, &["first", "second"], &["first", "second"]);
    asking.all().await;
    let call = format!("SELECT {s}.renames('first')");
    let mut gone = Vec::new();
    // (Everything goes when anybody makes a table in the database meanwhile, and the tests beside this one do.)
    for _ in 0..10 {
        shop.is_known().await;
        let change = async {
            let mut watch = watch(&shop.context, vec![&call]).await.expect("a server");
            let mut statements: Vec<(&str, &[Option<String>])> = vec![(call.as_str(), &[])];
            watch.around(&mut statements);
            assert_eq!(statements.len(), 3, "it is counted");
            let pool = shop.context.pool().expect("the pool of the project");
            let opened = crate::engine::postgres::Transaction::open(pool, "BEGIN").await;
            let mut transaction = opened.unwrap_or_else(|thrown| panic!("{thrown:?}"));
            let mut found = transaction.run(&statements, true).await.unwrap_or_else(|failed| panic!("{failed:?}"));
            watch.count(&mut found);
            assert_eq!(found.len(), 1, "what the statement gave");
            shop.app.meta.cache().invalidate(collection::INSTANCE_API_SETTINGS);
            watch.tell(true).await;
        };
        gone = Box::pin(asking.gone("a function", change)).await;
        if gone == ["first"] {
            break;
        }
    }
    assert_eq!(gone, ["first"]);
    shop.close().await;
}

/// The future of a request is moved with all it can ever hold : what looks at statements is no part of it.
#[test]
fn what_looks_at_statements_makes_no_request_larger() {
    fn size_of<A, F: Future>(_: impl Fn(A) -> F) -> usize {
        std::mem::size_of::<F>()
    }
    let watching = size_of(|(context, texts): (&'static Context, Vec<&'static str>)| watch(context, texts));
    let telling = size_of(|(watch, wrote): (Watch<'static>, bool)| watch.tell(wrote));
    assert!(watching <= 200 && telling <= 400, "{watching} and {telling} bytes");
    assert!(std::mem::size_of::<Watch<'_>>() <= 120, "{} bytes", std::mem::size_of::<Watch<'_>>());
}

/// Where the project's database is for the account of the project, whatever its instances call it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_database_of_a_project_is_found_whatever_its_instances_say() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_places").await else { return };
    let url = shop.context.db_url.clone();
    let (server, database) = url.rsplit_once('/').expect("a database");
    let of = |name: &str, connection: &str, more: Document| {
        let mut instance = doc! {
            "user": shop.account, "name": name, "active": true, "type": "POSTGRE_SQL_DB",
            "connectionStringForTesting": connection,
        };
        instance.extend(more);
        instance
    };
    let found = async || {
        let watched = Watched::read(&shop.app, &shop.context).await.expect("read");
        let names = watched.places.iter().map(|am| am.instance.get_str("name").unwrap_or_default().to_owned());
        let mut names: Vec<String> = names.collect();
        names.sort();
        names
    };
    assert_eq!(found().await, ["supabase"]);
    let elsewhere = server.replacen("127.0.0.1", "localhost.pooler.test", 1);
    let instances = vec![
        // On one server one is enough : what is told at one place is told at all of them.
        of("twin", &url, Document::new()),
        of("another_database", &format!("{server}/template1"), Document::new()),
        // The address of a pooler : nobody can tell it is the same server.
        of("pooler", &format!("{elsewhere}/{database}"), Document::new()),
        of("off", &format!("{elsewhere}/{database}"), doc! { "active": false }),
        of("of_mysql", "mysql://root@127.0.0.1:1/x", doc! { "type": "MYSQL_DB" }),
    ];
    shop.store(collection::INSTANCES, instances).await;
    let names = found().await;
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.contains(&"pooler".to_owned()), "{names:?}");
    assert!(names.iter().any(|name| name == "supabase" || name == "twin"), "{names:?}");
    // The answers of the twin go with a write of the project, though it is not among them.
    let settings = doc! {
        "user": shop.account, "instanceName": "twin", "databaseName": database, "collectionName": shop.table("notes"),
        "apiId": crate::consts::text::COLLECTION_SETTINGS, "enableCaching": true, "apiAccessType": "IS_PUBLIC",
    };
    shop.store(collection::INSTANCE_API_SETTINGS, vec![settings]).await;
    let notes = shop.table("notes");
    let twin = async || {
        let request = crate::request::ApiRequest {
            method: "GET".to_owned(),
            url: format!("{}/shop/twin/{database}/{notes}", crate::consts::path::GEN),
            params: doc! { "apiPath": "shop", "instanceName": "twin", "database": database, "collection": &notes },
            internals: Internals::default(),
            request_id: uuid::Uuid::new_v4().to_string(),
            ..crate::request::ApiRequest::default()
        };
        let api = crate::consts::InstanceApi { kind: crate::consts::InstanceApiKind::GetAll, schema: false };
        let envelope = Box::pin(crate::instance::call(&shop.app, request, api)).await.expect("an answer");
        assert_eq!(envelope.get("success"), Some(&bson::Bson::Boolean(true)), "{envelope}");
        envelope.get("data").cloned()
    };
    let first = twin().await;
    shop.settles().await;
    unseen(&shop, &format!("UPDATE {notes} SET body = 'unseen'")).await;
    assert_eq!(twin().await, first, "kept");
    let reply = shop.rest("PATCH", "notes?id=eq.1", None, r#"{"body":"new"}"#).await;
    assert_eq!(reply.status, 204);
    assert_ne!(twin().await, first, "the answer of the twin");
    shop.close().await;
}
