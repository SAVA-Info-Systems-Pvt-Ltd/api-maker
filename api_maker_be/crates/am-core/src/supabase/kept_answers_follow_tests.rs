//! Kept answers and what only the database of a project can tell : a function which puts its statement together, a trigger
//! which runs at the end of the transaction, a table of another server, a mutation of GraphQL, a policy which reads another
//! table, a change somebody made with a tool of his own. The tests need what the ones of `kept_answers_tests.rs` need : else
//! they do nothing.

use bson::{Document, doc};

use super::races_tests::{Caller, made, unseen};
use super::tests::{ASHA, Shop};
use super::*;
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

    async fn forget(&self) {
        self.shop.app.answers.remove(&format!("AM:temp:user:{}:*", self.shop.account.to_hex())).await;
    }

    /// The answers a change took, which are what the database holds then. The others are the ones which were kept before.
    async fn gone(&self, says: &str, change: impl Future<Output = ()>) -> Vec<String> {
        self.forget().await;
        let first = self.all().await;
        // (Another value each time : what was there before can be one of these.)
        let unseen_so = format!("unseen {}", uuid::Uuid::new_v4().simple());
        let changes: Vec<String> =
            self.tables.iter().map(|table| format!("UPDATE {table} SET name = '{unseen_so}'")).collect();
        unseen(self.shop, &changes.join(";\n")).await;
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
    let sources = Sources::of(app, shop.account, "supabase", "main", &all.each_ref().map(String::as_str)).await;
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
        for _ in 0..5 {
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
    let query = async { counted = Box::pin(shop.counted_by(query(&read))).await };
    let gone = Box::pin(asking.gone("a query", query)).await;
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
    // Nothing is kept of anything.
    let stored = shop.app.meta.database().collection::<Document>(collection::INSTANCE_API_SETTINGS);
    let of_account = doc! { "user": shop.account };
    stored.delete_many(of_account.clone()).await.expect("removed");
    let apis = shop.app.meta.database().collection::<Document>(collection::CUSTOM_APIS);
    apis.delete_many(of_account).await.expect("removed");
    for name in [collection::INSTANCE_API_SETTINGS, collection::CUSTOM_APIS] {
        shop.app.meta.cache().invalidate(name);
    }
    let update = format!("UPDATE {notes} SET body = 'new'");
    let watch = watch(&shop.context, vec![&update]).await.expect("a server");
    assert!(watch.foreseen.iter().all(Option::is_none), "nothing is kept");
    shop.keep_everything().await;
    let secret = Caller::secret(&shop);
    let first = secret.rows(&notes).await;
    unseen(&shop, &update).await;
    assert_eq!(secret.rows(&notes).await, first, "kept");
    watch.tell(true).await;
    assert_ne!(secret.rows(&notes).await, first, "what the transaction wrote");
    shop.close().await;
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
    unseen(&shop, &format!("UPDATE {notes} SET body = 'unseen'")).await;
    assert_eq!(twin().await, first, "kept");
    let reply = shop.rest("PATCH", "notes?id=eq.1", None, r#"{"body":"new"}"#).await;
    assert_eq!(reply.status, 204);
    assert_ne!(twin().await, first, "the answer of the twin");
    shop.close().await;
}
