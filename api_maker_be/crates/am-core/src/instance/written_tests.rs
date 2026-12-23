use bson::oid::ObjectId;

use super::*;
use crate::instance::kept_follow_tests::{Place as Database, on_a_server_of};
use crate::system::SystemApi;

fn texts<const N: usize>(texts: [&str; N]) -> BTreeSet<String> {
    texts.into_iter().map(str::to_owned).collect()
}

fn table(database: &str, name: &str) -> Table {
    (database.to_owned(), name.to_owned())
}

fn update<const N: usize>(columns: [&str; N]) -> Vec<Event> {
    let mut rows = Rows::default();
    rows.update(columns.map(str::to_owned).iter());
    rows.events()
}

#[test]
fn what_was_done_to_rows_is_what_somebody_said() {
    assert_eq!(Rows::default().events(), any_event(), "nobody said anything : it can be everything");
    let mut rows = Rows::default();
    rows.insert();
    assert_eq!(rows.events(), [Event::Insert]);
    rows.delete();
    assert_eq!(rows.events(), [Event::Insert, Event::Delete]);

    // One can be written as the column of its table (`orders.name`), too.
    assert_eq!(update(["Name", "orders.Id"]), [Event::Update(Columns::Some(texts(["id", "name", "orders.id"])))]);
    assert_eq!(update([]), [Event::Update(Columns::Some(BTreeSet::new()))], "an update of no column");
    rows.update([String::from("a")].iter());
    rows.update([String::from("b")].iter());
    let of_both = Event::Update(Columns::Some(texts(["a", "b"])));
    assert_eq!(rows.events(), [Event::Insert, of_both, Event::Delete]);
}

#[test]
fn the_answers_of_a_table_are_kept_by_its_settings_or_by_the_ones_of_its_database() {
    let keeps = Keeps {
        tables: BTreeMap::from([(
            ("pg".to_owned(), table("shop", "orders")),
            ("Shop".to_owned(), "public.Orders".to_owned()),
        )]),
        databases: BTreeMap::from([(("pg".to_owned(), "crm".to_owned()), "CRM".to_owned())]),
        ..Keeps::default()
    };
    assert_eq!(keeps.names_of("pg", &table("shop", "orders")), Some(("Shop", "public.Orders")));
    assert_eq!(keeps.names_of("pg", &table("crm", "anything")), Some(("CRM", "")));
    assert_eq!(keeps.names_of("pg", &table("shop", "notes")), None);
    assert_eq!(keeps.names_of("other", &table("shop", "orders")), None);
    assert!(keeps.answers() && keeps.anything());
    let of_tokens = Keeps { tokens: texts(["a|pg|users"]), ..Keeps::default() };
    assert!(of_tokens.anything() && !of_tokens.answers());
    assert!(!Keeps::default().anything());
    assert!(Keeps { of_system_apis: true, ..Keeps::default() }.answers());
}

/// What an account keeps is found by the names its settings and its custom APIs use, and is of the tables their servers have.
#[tokio::test]
async fn what_an_account_keeps_is_read_from_its_definitions() {
    let (app, _root) = crate::testing::app_on_store_with(
        "kept_of_an_account",
        &[("am__passDBEncryptDecrypt", crate::testing::DB_KEY)],
    )
    .await
    .expect("an application");
    let (user, stranger, report) = (ObjectId::new(), ObjectId::new(), ObjectId::new());
    let store = async |collection: &str, documents: Vec<Document>| {
        app.meta.database().collection::<Document>(collection).insert_many(documents).await.expect("stored");
        app.meta.cache().invalidate(collection);
    };
    let account = doc! { "_id": user, "apiPath": "shop", "active": true };
    store(collection::USERS, vec![account.clone()]).await;
    let instance = |name: &str, kind: &str, server: &str| {
        doc! { "user": user, "active": true, "name": name, "type": kind, "connectionStringForTesting": server }
    };
    let instances = vec![
        instance("supabase", "POSTGRE_SQL_DB", "postgres://a:b@127.0.0.1:1"),
        // Whatever database a call names : its connections go to this one.
        instance("named", "POSTGRE_SQL_DB", "postgres://a:b@127.0.0.1:1/Real"),
        instance("mysql", "MYSQL_DB", "mysql://a:b@127.0.0.1:1/real"),
        instance("mongodb", "MONGO_DB", "mongodb://127.0.0.1:1/real"),
    ];
    store(collection::INSTANCES, instances).await;
    let read = async |account: &Document| keeps_of(&app, &Arc::new(account.clone()), user).await.expect("read");
    let keeps = read(&account).await;
    assert!(!keeps.anything(), "{keeps:?}");

    let settings = |user: ObjectId, instance: &str, database: &str, table: &str, on: bool| {
        doc! {
            "user": user, "instanceName": instance, "databaseName": database, "collectionName": table,
            "apiId": text::COLLECTION_SETTINGS, "enableCaching": on,
        }
    };
    let kept = vec![
        settings(user, "supabase", "postgres", "public.Tasks", true),
        settings(user, "supabase", "postgres", "public.off", false),
        settings(user, "supabase", "Archive", text::DATABASE_SETTINGS, true),
        settings(user, "named", "other", "crm.calls", true),
        settings(user, "mysql", "Shop", "Orders", true),
        settings(user, "mongodb", "shop", "orders", true),
        settings(stranger, "supabase", "postgres", "public.secret", true),
    ];
    store(collection::INSTANCE_API_SETTINGS, kept).await;
    let custom_api = |id: ObjectId, active: bool, caching: bool, resets: &[&str]| {
        doc! {
            "_id": id, "user": user, "active": active, "name": id.to_hex(), "enableCaching": caching,
            "resetCacheOnModificationOf": resets,
        }
    };
    let of_report =
        ["DB:supabase:postgres:public.notes", "CA:other", "DB:mongodb:shop:orders", "DB:supabase", "DB:named:x:y"];
    let custom_apis = vec![
        custom_api(report, true, true, &of_report),
        custom_api(ObjectId::new(), true, false, &["DB:supabase:postgres:nobody"]),
        custom_api(ObjectId::new(), false, true, &["DB:supabase:postgres:nobody"]),
    ];
    store(collection::CUSTOM_APIS, custom_apis).await;
    let keeps = read(&account).await;
    let of = |instance: &str, database: &str, name: &str| (instance.to_owned(), table(database, name));
    let named = |database: &str, name: &str| (database.to_owned(), name.to_owned());
    let tables = BTreeMap::from([
        (of("supabase", "postgres", "tasks"), named("postgres", "public.Tasks")),
        (of("named", "real", "crm.calls"), named("other", "crm.calls")),
        (of("mysql", "shop", "orders"), named("Shop", "Orders")),
        (of("mongodb", "shop", "orders"), named("shop", "orders")),
    ]);
    assert_eq!(keeps.tables, tables);
    let databases = BTreeMap::from([(("supabase".to_owned(), "archive".to_owned()), "Archive".to_owned())]);
    assert_eq!(keeps.databases, databases);
    let answers = || vec![format!("AM:temp:user:{}:custom-api:{}", user.to_hex(), report.to_hex())];
    let lists = BTreeMap::from([
        (of("supabase", "postgres", "notes"), answers()),
        (of("mongodb", "shop", "orders"), answers()),
        (of("named", "real", "y"), answers()),
    ]);
    assert_eq!(keeps.lists, lists);
    assert_eq!(keeps.named, texts(["archive", "postgres", "real", "shop"]));
    assert!(!keeps.of_system_apis && keeps.tokens.is_empty() && keeps.answers());

    // One which does something is never kept, whatever its settings say.
    let system_api = |api: SystemApi| doc! { "user": user, "apiId": api.id(), "active": true, "enableCaching": true };
    store(collection::SYSTEM_API_SETTINGS, vec![system_api(SystemApi::EmitEvent)]).await;
    assert!(!read(&account).await.of_system_apis);
    store(collection::SYSTEM_API_SETTINGS, vec![system_api(SystemApi::GetTableMeta)]).await;
    assert!(read(&account).await.of_system_apis);

    // The tables tokens are read from.
    let provider = |user: ObjectId, kind: &str, instance: &str, table: &str| {
        doc! { "user": user, "name": table, "generatorType": kind, "instance": instance, "collection": table }
    };
    let providers = vec![
        provider(user, "DB_TOKEN_GENERATOR", "supabase", "public.Users"),
        provider(user, "", "mysql", "people"),
        provider(user, "AWS_COGNITO", "mysql", "nobody"),
        provider(stranger, "DB_TOKEN_GENERATOR", "mysql", "nobody"),
    ];
    store(collection::AUTH_PROVIDERS, providers).await;
    let key = |of: &str| format!("{}|{of}", user.to_hex());
    assert_eq!(read(&account).await.tokens, BTreeSet::from([key("supabase|users"), key("mysql|people")]));
}

/// What a write makes old is worked out with what its request knows of its instance. One which began before the instance was on
/// another server leaves nothing for the next one, which can reach the tables of more instances.
#[tokio::test]
async fn what_a_write_of_a_request_of_before_makes_old_is_not_taken_for_the_next_one() {
    let (app, _root) = crate::testing::app_on_store_with("moved_plan", &[]).await.expect("an application");
    app.links.wait_as_in_use();
    let user = ObjectId::new();
    let store = async |collection: &str, documents: Vec<Document>| {
        let stored = app.meta.database().collection::<Document>(collection);
        stored.delete_many(Document::new()).await.expect("removed");
        stored.insert_many(documents).await.expect("stored");
        app.meta.cache().invalidate(collection);
    };
    let instance = |name: &str, port: u16| {
        let server = format!("postgres://a:b@127.0.0.1:{port}/shop");
        doc! {
            "user": user, "active": true, "name": name, "type": "POSTGRE_SQL_DB", "connectionStringForTesting": server,
        }
    };
    store(collection::USERS, vec![doc! { "_id": user, "apiPath": "shop", "active": true }]).await;
    let settings = doc! {
        "user": user, "instanceName": "moved", "databaseName": "shop", "collectionName": "public.orders",
        "apiId": text::COLLECTION_SETTINGS, "enableCaching": true,
    };
    store(collection::INSTANCE_API_SETTINGS, vec![settings]).await;
    store(collection::INSTANCES, vec![instance("moved", 1), instance("other", 2)]).await;
    let request = async || {
        let account = app.find_one(collection::USERS, doc! { "_id": user }).await.expect("read").expect("the account");
        let moved = doc! { "name": "moved", "user": user };
        let instance = app.find_one(collection::INSTANCES, moved).await.expect("read").expect("the instance");
        crate::sites::instances::reach(&app, &account, instance, "shop", "").await.expect("reached").0
    };
    // The instances whose tables a write can change, whoever says how it is written.
    let told = async |am: &AmData| {
        let generation = app.written.plans.generation();
        let keeps = keeps(&app, &am.common).await.expect("it is known what is kept");
        let table = app.links.table(&app, am, "shop", "orders");
        let what = What { table, events: vec![Event::Insert], is_own: false };
        let of_api = plan(&app, am, &keeps, &what, generation).await;
        let mut of_statement = made_old(&app, am, &keeps, None, "shop", None).await;
        of_statement.graph.clone_from(&of_api.graph);
        assert_eq!(of_api.stale, of_statement.stale);
        let is_of = |name: &str| {
            let place = Place::new(&user.to_hex(), name);
            of_api.stale.counts(&place)
        };
        ["moved", "other"].map(is_of)
    };
    let before = request().await;
    assert_eq!(told(&before).await, [true, false]);
    store(collection::INSTANCES, vec![instance("moved", 2), instance("other", 2)]).await;
    assert_eq!(told(&before).await, [true, false], "it knows where its instance was");
    let after = request().await;
    assert_eq!(told(&after).await, [true, true], "the next one is on the server of the other instance");
    assert_eq!(told(&before).await, [true, false], "each goes by what it knows");
}

/// The database of a test, as [`plan`] is asked about it.
struct Asked<'a> {
    of: &'a Database,
    am: AmData,
    keeps: Arc<Keeps>,
}

impl<'a> Asked<'a> {
    async fn of(of: &'a Database) -> Self {
        let am = of.reach().await;
        let keeps = keeps(&of.shop.app, &am.common).await.expect("it is known what is kept");
        Self { of, am, keeps }
    }

    async fn plan(&self, table: &str, events: Vec<Event>) -> Arc<Plan> {
        self.plan_of(table, events, self.of.shop.app.written.plans.generation()).await
    }

    /// `generation` : when it was asked what is kept.
    async fn plan_of(&self, table: &str, events: Vec<Event>, generation: u64) -> Arc<Plan> {
        let app = &self.of.shop.app;
        let table = app.links.table(app, &self.am, &self.of.server.database, table);
        plan(app, &self.am, &self.keeps, &What { table, events, is_own: false }, generation).await
    }

    async fn foresee(&self, texts: &[&str]) -> Option<Foreseen> {
        foresee(&self.of.shop.app, &self.am, texts).await
    }

    /// What is told of when rows of these tables can be others : of the instance which keeps the answers of its database, and
    /// of the one which is on the same server.
    fn stale(&self, tables: &[&str]) -> Stale {
        self.stale_of(&["sql", "server"], tables)
    }

    fn stale_of(&self, instances: &[&str], tables: &[&str]) -> Stale {
        let database = &self.of.server.database;
        let mut stale = Stale::default();
        for instance in instances {
            let keeps = *instance == "sql";
            let place = Place::new(&self.of.shop.account.to_hex(), instance);
            stale.any_table(&place, database);
            for table in tables {
                stale.table(&place, database, table);
                if keeps {
                    stale.answers_of(&place, database, &format!("public.{table}"));
                }
            }
        }
        stale
    }

    /// Nobody keeps anything, from now on.
    async fn keep_nothing(&mut self) {
        let app = &self.of.shop.app;
        for collection in [collection::INSTANCE_API_SETTINGS, collection::SYSTEM_API_SETTINGS] {
            let stored = app.meta.database().collection::<Document>(collection);
            let off = doc! { "$set": { "enableCaching": false } };
            stored.update_many(doc! { "user": self.of.shop.account }, off).await.expect("the settings");
            app.meta.cache().invalidate(collection);
        }
        self.keeps = keeps(app, &self.am.common).await.expect("it is known what is kept");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_a_write_makes_old_is_worked_out_once() {
    on_a_server_of("POSTGRE_SQL_DB", "plans", async |place| {
        let mut asked = Asked::of(&place).await;
        let of_names = asked.plan("customers", update(["name"])).await;
        assert_eq!(of_names.stale, asked.stale(&["customers", "named_orders", "short_orders"]));
        assert!(of_names.is_told, "the answers of the database are kept");
        let again = asked.plan("customers", update(["name"])).await;
        assert!(Arc::ptr_eq(&of_names, &again), "the same write");
        // Nothing goes by this column, as nothing goes by the other one.
        let again = asked.plan("customers", update(["city"])).await;
        assert!(Arc::ptr_eq(&of_names, &again), "another column nothing goes by");
        let of_keys = asked.plan("customers", update(["ID"])).await;
        let with_rows = ["customers", "orders", "visits", "changes", "totals", "named_orders", "short_orders"];
        let more = ["of_a_function"];
        let with_keys = asked.stale(&[&with_rows[..], &more[..]].concat());
        assert_eq!(of_keys.stale, with_keys, "the column foreign keys go by");

        // The database is read once more. As long as it says the same, nothing is worked out again.
        let links = &place.shop.app.links;
        let version = links.version();
        links.grow_old();
        assert!(Arc::ptr_eq(&of_names, &asked.plan("customers", update(["name"])).await), "while it is read");
        while links.version() == version {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        assert!(Arc::ptr_eq(&of_names, &asked.plan("customers", update(["name"])).await), "once it was read");
        place.run("CREATE VIEW another AS SELECT id, name FROM notes").await;
        place.shop.app.links.start_anew();
        let anew = asked.plan("customers", update(["name"])).await;
        assert!(!Arc::ptr_eq(&of_names, &anew));
        assert_eq!(anew.stale, of_names.stale);
        // Something an account keeps can be another.
        let app = &place.shop.app;
        let before = app.written.plans.generation();
        app.meta.cache().invalidate(collection::CUSTOM_APIS);
        // (This one was asked for before that : what is kept can be another now, so nobody else is given it.)
        let late = asked.plan_of("customers", update(["name"]), before).await;
        assert_eq!((late.stale == anew.stale, app.written.plans.len()), (true, 0));
        let next = asked.plan("customers", update(["name"])).await;
        assert!(!Arc::ptr_eq(&anew, &next) && !Arc::ptr_eq(&late, &next));
        assert_eq!(app.written.plans.len(), 1);

        // Another server on which nothing is kept : whoever asks for a table is asked before Redis is.
        asked.keep_nothing().await;
        let nobody = asked.plan("customers", update(["name"])).await;
        assert!(!nobody.is_told && !nobody.stale.is_empty());
        drop(asked);
        place.close().await;
        Vec::new()
    })
    .await;
}

/// A write which reaches very many tables counts for their database : what it does not reach goes too, and nothing old stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_write_which_reaches_many_tables_counts_for_all_of_them() {
    on_a_server_of("POSTGRE_SQL_DB", "many", async |place| {
        let views = |from: usize, to: usize| {
            format!(
                "DO $$ BEGIN FOR i IN {from}..{to} LOOP EXECUTE format('CREATE VIEW many_%s AS SELECT id, name FROM notes', i); END LOOP; END $$"
            )
        };
        let asked = Asked::of(&place).await;
        // The table, the view of every test, and these.
        place.run(&views(1, MOST_TABLES - 2)).await;
        place.shop.app.links.start_anew();
        let each = asked.plan("notes", vec![Event::Delete]).await;
        let views_of = |last: usize| (1..=last).map(|at| format!("many_{at}")).collect::<Vec<_>>();
        let names = views_of(MOST_TABLES - 2);
        let mut tables = vec!["notes", "all_notes"];
        tables.extend(names.iter().map(String::as_str));
        assert_eq!(each.stale, asked.stale(&tables));

        place.run(&views(MOST_TABLES - 1, MOST_TABLES - 1)).await;
        place.shop.app.links.start_anew();
        let all = asked.plan("notes", vec![Event::Delete]).await;
        let mut of_database = Stale::default();
        for instance in ["sql", "server"] {
            let of = Place::new(&place.shop.account.to_hex(), instance);
            of_database.database(&of, &place.server.database);
            of_database.any_table(&of, &place.server.database);
            of_database.made(&of, &place.server.database);
        }
        assert_eq!(all.stale, of_database);
        let last = format!("many_{}", MOST_TABLES - 1);
        let first = place.rows(&last).await;
        place.call("notes", crate::instance::kept_deep_tests::plain(crate::consts::InstanceApiKind::DeleteById), Bson::Undefined).await;
        assert_ne!(place.rows(&last).await, first);
        drop(asked);
        place.close().await;
        Vec::new()
    })
    .await;
}

#[test]
fn a_text_which_comes_again_is_read_once() {
    let texts = Texts::default();
    let write = "UPDATE orders SET name = $1 WHERE id = $2";
    let first = texts.read(Kind::PostgreSql, write);
    assert_eq!(texts.known.read().len(), 0, "it can be one with its values in it");
    let second = texts.read(Kind::PostgreSql, write);
    let third = texts.read(Kind::PostgreSql, write);
    assert!(Arc::ptr_eq(&second, &third) && !Arc::ptr_eq(&first, &second));
    assert_eq!(first.does, third.does);
    assert_eq!(third.does, sql::read_any(Kind::PostgreSql, write));

    // Another database can take the same text for something else.
    let other = "SELECT 1 FROM a /*! JOIN c */ WHERE b = \"c\" -- d";
    let of = |kind: Kind| {
        texts.read(kind, other);
        texts.read(kind, other)
    };
    let (of_mysql, of_postgresql) = (of(Kind::MySql), of(Kind::PostgreSql));
    assert_ne!(of_mysql.does, of_postgresql.does, "MySQL reads what is in this comment");
    for (kind, known) in [(Kind::MySql, of_mysql), (Kind::PostgreSql, of_postgresql)] {
        assert_eq!(known.does, sql::read_any(kind, other), "{kind:?}");
    }

    // Texts with their values in them come once : none is kept.
    let kept = texts.known.read().len();
    for value in 0..5_000 {
        texts.read(Kind::MySql, &format!("SELECT * FROM a WHERE b = {value}"));
    }
    assert_eq!(texts.known.read().len(), kept);

    // There are never more than so many.
    for at in 0..MOST_TEXTS + 10 {
        let text = format!("SELECT * FROM a_{at}");
        for _ in 0..3 {
            let known = texts.read(Kind::MySql, &text);
            assert_eq!(known.does, sql::read_any(Kind::MySql, &text));
        }
        assert!(texts.known.read().len() <= MOST_TEXTS);
    }
    assert!(!texts.known.read().is_empty());
}

/// What statements make old is found by what they do : the values in their texts say nothing.
#[test]
fn statements_which_do_the_same_have_the_same_number() {
    let number = |text: &str| Known::of(sql::read_any(Kind::PostgreSql, text)).number();
    let one = number("UPDATE orders SET name = 'one' WHERE id = 1");
    for same in [
        "UPDATE orders SET name = 'another' WHERE id = 72 OR id = 5",
        "update ORDERS set NAME = $1 where Id = $2",
        "/* by nobody */ UPDATE orders\n SET name = 'it''s' WHERE id IN (1, 2)",
    ] {
        assert_eq!(number(same), one, "{same}");
    }
    let mut met = std::collections::HashSet::from([one]);
    for other in [
        "UPDATE orders SET id = 1 WHERE id = 2",
        "UPDATE orders SET name = 'one', id = 1 WHERE id = 2",
        "UPDATE notes SET name = 'one' WHERE id = 1",
        "UPDATE crm.orders SET name = 'one' WHERE id = 1",
        "DELETE FROM orders WHERE id = 1",
        "INSERT INTO orders (name) VALUES ('one')",
        "UPDATE orders SET name = named(1) WHERE id = 1",
        "UPDATE orders SET name = lower('one') WHERE id = 1",
        "UPDATE orders SET name = (SELECT name FROM notes)",
        "UPDATE orders SET name = 'one' WHERE id = 1; COMMIT",
        "UPDATE orders SET name = 'one' WHERE id = 1; CREATE INDEX ON orders (name)",
        "TRUNCATE orders",
        "SELECT name FROM orders WHERE id = 1",
    ] {
        assert!(met.insert(number(other)), "{other}");
    }
}

/// What a statement somebody wrote makes old is worked out once, too : until something else is known of the database, or
/// something else is kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_a_statement_makes_old_is_worked_out_once() {
    on_a_server_of("POSTGRE_SQL_DB", "sent", async |place| {
        let mut asked = Asked::of(&place).await;
        let app = Arc::clone(&place.shop.app);
        let run = async |statement: &str| {
            let query = Bson::from(statement);
            crate::instance::statements::ran(&app, &asked.am, &place.server.database, &query, None, None).await;
        };
        let plans = || {
            let plans = app.written.plans.len();
            app.written.texts.known.read().len() * 100 + plans
        };
        asked.plan("orders", vec![Event::Delete]).await;
        app.written.plans.clear();
        let rename = "UPDATE customers SET name = $1";
        run(rename).await;
        assert_eq!(plans(), 1, "it can be one which never comes again : its text is not kept");
        run(rename).await;
        assert_eq!(plans(), 101);
        let key = {
            let homes = app.links.homes(&app, &asked.am, &place.server.database).await;
            number_of_statements(&app, &asked.am, &homes, &app.written.read(Kind::PostgreSql, rename))
        };
        let made = || app.written.plans.get(&key).expect("what it makes old");
        let first = made();
        assert_eq!(first.stale, asked.stale(&["customers", "named_orders", "short_orders"]));
        assert!(first.is_told);
        run(rename).await;
        assert!(Arc::ptr_eq(&first, &made()), "the same statement");
        for value in 0..20 {
            run(&format!("UPDATE customers SET name = 'name {value}'")).await;
        }
        assert_eq!(plans(), 101, "statements which do the same");

        // What only reads is not followed at all, and what writes no table makes nothing old.
        for text in ["SELECT name FROM customers", "SELECT count(*) FROM customers"] {
            for _ in 0..3 {
                run(text).await;
            }
        }
        assert_eq!(plans(), 301);

        // The database is another now.
        place.run("CREATE VIEW another AS SELECT id, name FROM customers").await;
        app.links.start_anew();
        app.links.known(&app, &asked.am, &asked.of.server.database, &asked.keeps.named).await.expect("read");
        assert!(Arc::ptr_eq(&first, &made()), "nobody asked yet");
        run(rename).await;
        assert!(!Arc::ptr_eq(&first, &made()));
        assert_eq!(made().stale, asked.stale(&["another", "customers", "named_orders", "short_orders"]));

        // A statement which changes tables is looked at each time.
        for _ in 0..3 {
            run("ALTER TABLE customers ADD COLUMN IF NOT EXISTS extra INT").await;
        }
        assert_eq!(app.written.texts.known.read().len(), 4);
        assert!(app.written.plans.len() <= 1, "nothing is remembered of it");
        // Something else is kept.
        app.meta.cache().invalidate(collection::CUSTOM_APIS);
        assert!(app.written.plans.get(&key).is_none());
        asked.keep_nothing().await;
        let query = Bson::from(rename);
        crate::instance::statements::ran(&app, &asked.am, &place.server.database, &query, None, None).await;
        assert!(app.written.plans.is_empty(), "nobody keeps anything");
        drop(asked);
        place.close().await;
        Vec::new()
    })
    .await;
}

/// What a statement makes old is worked out with what its request knows of its instance. What one of before worked out, whose
/// instance was on another server, is not taken for the next one, which can reach the tables of more instances.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_a_statement_of_before_makes_old_is_not_taken_for_the_next_one() {
    on_a_server_of("POSTGRE_SQL_DB", "moved_sent", async |place| {
        let app = Arc::clone(&place.shop.app);
        let named = doc! { "user": place.shop.account, "name": "sql" };
        let stored = app.meta.database().collection::<Document>(collection::INSTANCES);
        let saved = stored.find_one(named.clone()).await.expect("read").expect("the instance");
        // (`127.1` is this machine, too. Nobody but the machine knows that.)
        let at = async |host: &str| {
            let mut moved = saved.clone();
            let text = saved.get_str("connectionStringForTesting").expect("a text").replacen("127.0.0.1", host, 1);
            moved.insert("connectionStringForTesting", text);
            stored.replace_one(named.clone(), moved).await.expect("saved");
            app.meta.cache().invalidate(collection::INSTANCES);
            let moved = app.find_one(collection::INSTANCES, named.clone()).await.expect("read").expect("the instance");
            let am = place.reach_by(&moved).await.0;
            let keeps = keeps(&app, &am.common).await.expect("it is known what is kept");
            Asked { of: &place, am, keeps }
        };
        let before = at("127.1").await;
        let after = at("127.0.0.1").await;
        let database = place.server.database.clone();
        app.links.known(&app, &after.am, &database, &after.keeps.named).await.expect("read");
        let reached = ["customers", "named_orders", "short_orders"];
        let (of_one, of_both) = (after.stale_of(&["sql"], &reached), after.stale(&reached));
        let rename = "UPDATE customers SET name = $1";
        for (asked, wanted, says) in [
            (&before, &of_one, "of before"),
            (&after, &of_both, "the next one"),
            (&before, &of_one, "of before, again"),
        ] {
            crate::instance::statements::ran(&app, &asked.am, &database, &Bson::from(rename), None, None).await;
            let homes = app.links.homes(&app, &asked.am, &database).await;
            let does = app.written.read(Kind::PostgreSql, rename);
            let made = app.written.plans.get(&number_of_statements(&app, &asked.am, &homes, &does));
            assert_eq!(made.expect("what it makes old").stale, *wanted, "a statement, {says}");
            let foreseen = asked.foresee(&["SELECT set_config('role', $1, true)", rename]).await;
            let Some(Foreseen::Plan(plan)) = foreseen else { panic!("{foreseen:?}") };
            assert_eq!(plan.stale, *wanted, "a statement of an endpoint, {says}");
        }
        drop((before, after));
        place.close().await;
        Vec::new()
    })
    .await;
}

/// Nobody can say in which database a statement ran : it can have written any table with the name it says, so everything which is
/// kept of its server goes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_everything_goes_with_a_write_nobody_knows_the_place_of() {
    on_a_server_of("MYSQL_DB", "nowhere", async |place| {
        let asked = Asked::of(&place).await;
        let app = Arc::clone(&place.shop.app);
        let write = app.written.read(Kind::MySql, "UPDATE customers SET name = 'new'");
        for (home, goes) in [(place.server.database.as_str(), false), (links::NOWHERE, true)] {
            // (Whoever tells first waits until it is known how the tables hang together.)
            tell_of_statements(&app, &asked.am, &[home.to_owned()], &write).await;
            for table in ["notes", "archive"] {
                let first = place.rows(if table == "notes" { table } else { "all_notes" }).await;
                place.run("UPDATE notes SET name = CONCAT(name, '.')").await;
                tell_of_statements(&app, &asked.am, &[home.to_owned()], &write).await;
                let next = place.rows(if table == "notes" { table } else { "all_notes" }).await;
                assert_eq!(next != first, goes, "{home} : {table}");
                place.shop.forget().await;
            }
        }
        drop(asked);
        place.close().await;
        Vec::new()
    })
    .await;
}

/// A write is followed into every database of its server somebody asks for, through whichever instance : as that is now, and not
/// as it was known a while ago. Nobody can say it while Redis is away : everything which is kept of the server goes then.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_a_write_is_followed_into_the_databases_somebody_asks_for() {
    on_a_server_of("MYSQL_DB", "around", async |place| {
        let asked = Asked::of(&place).await;
        let app = Arc::clone(&place.shop.app);
        let lease = std::time::Duration::from_millis(500);
        app.answers.go_by_what_is_known_for(lease);
        let around = async || {
            let around = databases_around(&app, &asked.am, &asked.keeps).await;
            around.map(|around| around.iter().cloned().collect::<Vec<_>>())
        };
        let named = |more: &[&str]| {
            let more = more.iter().map(|database| (*database).to_owned());
            Some(asked.keeps.named.iter().cloned().chain(more).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>())
        };
        assert_eq!(around().await, named(&[]), "nobody asks for another one");
        let account = place.shop.account.to_hex();
        for (instance, database, so_far) in [("sql", "crm", &["crm"][..]), ("server", "far", &["crm", "far"])] {
            let at = Place::new(&account, instance);
            app.answers.are_asked_for_since_a_minute(&at, database, &["orders"]).await;
            tokio::time::sleep(lease).await;
            assert_eq!(around().await, named(so_far), "{database} is asked for through {instance}");
        }
        // An instance which is not on this server, and an account which has nothing to do with this one.
        for (of, instance) in [(account.clone(), "elsewhere"), (ObjectId::new().to_hex(), "sql")] {
            app.answers.are_asked_for_since_a_minute(&Place::new(&of, instance), "other", &["orders"]).await;
        }
        tokio::time::sleep(lease).await;
        assert_eq!(around().await, named(&["crm", "far"]));

        // The write of an API, a statement, and a change of a table are followed there : these databases are read with the own one.
        let is_asked = |database: &str| app.links.is_asked_for(&app, &asked.am, database);
        assert!(!is_asked("crm") && !is_asked("far"), "nobody wrote yet");
        asked.plan("notes", vec![Event::Delete]).await;
        assert!(is_asked("crm") && is_asked("far"), "a write of an API");
        let rename = app.written.read(Kind::MySql, "UPDATE customers SET name = 'new'");
        let homes = [place.server.database.clone()];
        for says in ["a statement", "a table which was changed"] {
            app.links.start_anew();
            assert!(!is_asked("crm"));
            if says == "a statement" {
                tell_of_statements(&app, &asked.am, &homes, &rename).await;
            } else {
                tell_of_changed(&app, &asked.am, &BTreeSet::from([table(&place.server.database, "notes")])).await;
            }
            assert!(is_asked("crm") && is_asked("far"), "{says}");
        }

        // Redis does not answer, and what was known is too old.
        app.answers.redis_is_away(true);
        tokio::time::sleep(lease).await;
        assert_eq!(around().await, None);
        let all = asked.plan("notes", vec![Event::Delete]).await;
        let mut everything = Stale::default();
        for instance in ["sql", "server"] {
            everything.instance(&Place::new(&account, instance));
        }
        assert!(all.is_told);
        assert_eq!(all.stale, everything);
        app.answers.redis_is_away(false);
        app.answers.every_write_tells();
        drop(asked);
        place.close().await;
        Vec::new()
    })
    .await;
}

/// What an account keeps can become something else while it is worked out : what began before that is kept for nobody.
#[tokio::test]
async fn what_an_account_keeps_is_not_remembered_when_it_changed_meanwhile() {
    let (app, _root) = crate::testing::app_on_store_with("kept_meanwhile", &[]).await.expect("an application");
    let user = ObjectId::new();
    let store = async |collection: &str, document: Document| {
        app.meta.database().collection::<Document>(collection).insert_one(document).await.expect("stored");
        app.meta.cache().invalidate(collection);
    };
    store(collection::USERS, doc! { "_id": user, "apiPath": "shop", "active": true }).await;
    let account = app.find_one(collection::USERS, doc! { "_id": user }).await.expect("read").expect("the account");
    let am = crate::instance::context::of_account(&app, account).await.expect("the account");
    for changed in [collection::USERS, collection::INSTANCE_API_SETTINGS, collection::CUSTOM_APIS] {
        READ_FROM.iter().for_each(|collection| app.meta.cache().invalidate(collection));
        let mut asked = Box::pin(keeps_anew(&app, &am));
        assert!(futures_util::poll!(asked.as_mut()).is_pending(), "it is being read");
        app.meta.cache().invalidate(changed);
        assert!(asked.await.is_some(), "who asked is told");
        assert!(app.written.keeps.get(&user).is_none(), "{changed} : nobody else is told that");
    }
    assert!(keeps(&app, &am).await.is_some() && app.written.keeps.get(&user).is_some());
}

/// A write by an API of the schema of a table tells the kept answers of the tables which refer to it, whether their settings keep
/// these or not : the rows of the table are in them. One without the schema leaves that to what each answer is made of.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_write_by_a_schema_tells_the_tables_which_refer_to_its_own() {
    use crate::consts::{InstanceApi, InstanceApiKind as K};
    use crate::instance::kept_deep_tests::{Keeping, Shop, plain, schema};

    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open_with("kept_referring", Keeping::OnlyThe("orders"), &[]).await else { return };
    let (app, database) = (&shop.app, shop.rows.name());
    let plan_of = async |api: InstanceApi| {
        let account = app.find_one(collection::USERS, doc! { "_id": shop.account }).await.expect("read");
        let instance = app.find_one(collection::INSTANCES, doc! { "user": shop.account, "name": "mongo" }).await;
        let (account, instance) = (account.expect("the account"), instance.expect("read").expect("the instance"));
        let reached = crate::sites::instances::reach(app, &account, instance, database, "").await;
        let mut am = reached.expect("the database of the test").0;
        am.kind = api;
        let of = &mut am.common.api;
        (of.instance_name, of.database_name) = ("mongo".to_owned(), database.to_owned());
        "customers".clone_into(&mut of.collection_name);
        let generation = app.written.plans.generation();
        let keeps = keeps(app, &am.common).await.expect("it is known what is kept");
        let table = app.links.table(app, &am, database, "customers");
        plan(app, &am, &keeps, &What { table, events: vec![Event::Delete], is_own: true }, generation).await
    };
    let without = plan_of(plain(K::UpdateById)).await;
    assert!(!without.is_told, "nobody keeps a customer : whoever asks for one is asked first");
    let with = plan_of(schema(K::UpdateById)).await;
    let mut orders_too = without.stale.clone();
    orders_too.group(&format!("AM:temp:user:{}:instance-api:mongo:{database}:orders", shop.account.to_hex()));
    assert_ne!(without.stale, orders_too);
    assert_eq!(with.stale, orders_too);
    assert!(with.is_told, "whoever asks");
    assert!(Arc::ptr_eq(&without, &plan_of(plain(K::UpdateById)).await), "each is worked out once");
    assert!(Arc::ptr_eq(&with, &plan_of(schema(K::UpdateById)).await));
    shop.close().await;
}

/// Who asks for which tables is read again beside a statement or a script which can write, once that gets old : not beside one
/// which reads, and not when nothing is kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_who_asks_for_which_tables_is_read_beside_what_writes() {
    on_a_server_of("POSTGRE_SQL_DB", "beside", async |place| {
        let mut asked = Asked::of(&place).await;
        let app = Arc::clone(&place.shop.app);
        let lease = std::time::Duration::from_millis(600);
        app.answers.go_by_what_is_known_for(lease);
        let of_instance = app.links.place(&app, &asked.am);
        let begins = async |asked: &Asked<'_>, what: &str| {
            let sent = Bson::from(what);
            match what {
                "a script" => {
                    crate::instance::statements::Script::begins(&app, &asked.am, &place.server.database).await;
                }
                "a write of an API" => super::begins(&app, &asked.am),
                _ => drop(crate::instance::statements::runs_next(&app, &asked.am, &sent)),
            }
            // (Nobody waits for it but the test.)
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            !app.answers.is_due(&of_instance)
        };
        asked.plan("orders", vec![Event::Delete]).await;
        assert!(keeps_anything(&app, &asked.am).await);
        for (what, is_read) in [
            ("SELECT name FROM orders", false),
            ("UPDATE notes SET name = 'x'", true),
            ("SELECT count(*) FROM notes", false),
            ("a script", true),
            ("a write of an API", true),
            ("SELECT note_change('x')", true),
        ] {
            tokio::time::sleep(lease).await;
            assert!(app.answers.is_due(&of_instance), "{what} : it is old");
            assert_eq!(begins(&asked, what).await, is_read, "{what}");
        }
        asked.keep_nothing().await;
        keeps_anything(&app, &asked.am).await;
        tokio::time::sleep(lease).await;
        for what in ["UPDATE notes SET name = 'x'", "a script", "a write of an API"] {
            assert!(!begins(&asked, what).await, "{what} : nothing is kept");
        }
        assert!(crate::instance::statements::runs_next(&app, &asked.am, &Bson::from("DROP TABLE notes")).is_none());
        app.answers.every_write_tells();
        drop(asked);
        place.close().await;
        Vec::new()
    })
    .await;
}

/// What the endpoints of Supabase send is worked out before it runs, once for the same texts.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_statements_make_old_is_worked_out_before_they_run() {
    on_a_server_of("POSTGRE_SQL_DB", "foreseen", async |place| {
        let mut asked = Asked::of(&place).await;
        let app = Arc::clone(&place.shop.app);
        let renames = ["SELECT set_config('role', $1, true)", "UPDATE \"public\".\"orders\" SET name = $1"];
        let read = async || {
            let database = asked.of.server.database.clone();
            app.links.known(&app, &asked.am, &database, &asked.keeps.named).await.expect("read");
        };
        app.links.start_anew();
        let first = asked.foresee(&renames).await;
        assert!(matches!(first, Some(Foreseen::Later(_))), "nobody knows the database yet : {first:?}");
        read().await;

        let Some(Foreseen::Plan(plan)) = asked.foresee(&renames).await else { panic!("a plan") };
        let reached = ["orders", "changes", "totals", "named_orders", "short_orders", "of_a_function"];
        assert_eq!(plan.stale, asked.stale(&reached));
        assert!(!plan.goes_by_rows, "a trigger runs");
        let Some(Foreseen::Plan(again)) = asked.foresee(&renames).await else { panic!("a plan") };
        assert!(Arc::ptr_eq(&plan, &again), "the same texts");
        let seen = super::seen(&app);
        assert_eq!(seen, super::seen(&app));
        place.run("CREATE VIEW another AS SELECT id, name FROM notes").await;
        app.links.start_anew();
        assert_ne!(seen, super::seen(&app));
        read().await;
        let Some(Foreseen::Plan(anew)) = asked.foresee(&renames).await else { panic!("a plan") };
        assert!(!Arc::ptr_eq(&plan, &anew), "what is known of the database can be another");
        assert_eq!(plan.stale, anew.stale);

        // No row, nothing old : no trigger runs for a statement which finds none.
        let Some(Foreseen::Plan(plan)) = asked.foresee(&["UPDATE totals SET name = $1"]).await else {
            panic!("a plan")
        };
        assert!(plan.goes_by_rows);
        assert_eq!(plan.stale, asked.stale(&["totals"]));
        // What a function writes is known by its text.
        let Some(Foreseen::Plan(plan)) = asked.foresee(&["SELECT note_change($1)"]).await else { panic!("a plan") };
        assert_eq!(plan.stale, asked.stale(&["changes", "totals"]));
        assert!(asked.foresee(&["SELECT * FROM orders", "SELECT set_config('a', $1, true)"]).await.is_none());
        place
            .run("CREATE FUNCTION anything(what TEXT) RETURNS void LANGUAGE plpgsql AS $$ BEGIN EXECUTE what; END $$")
            .await;
        app.links.start_anew();
        read().await;
        let any = asked.foresee(&["SELECT anything($1)"]).await;
        assert!(matches!(any, Some(Foreseen::Counted(_))), "only the database can tell : {any:?}");
        for text in
            ["CREATE TABLE new (id INT)", "DROP TRIGGER orders_changed ON orders", "CREATE INDEX one ON notes (id)"]
        {
            let what = asked.foresee(&[text]).await;
            assert!(matches!(what, Some(Foreseen::Later(_))), "{text} : {what:?}");
        }

        // Nothing is kept : nobody looks at a statement, or at the database.
        asked.keep_nothing().await;
        app.links.start_anew();
        assert!(asked.foresee(&renames).await.is_none());
        assert!(!keeps_anything(&app, &asked.am).await);
        let renamed = Bson::from("UPDATE orders SET name = 'x'");
        crate::instance::statements::ran(&app, &asked.am, &place.server.database, &renamed, None, None).await;
        begins(&app, &asked.am);
        prepare(&app, &asked.am).await;
        assert!(app.links.was_never_asked());
        drop(asked);
        place.close().await;
        Vec::new()
    })
    .await;
}

/// The users of tokens can be read from a table a trigger writes, or from a view.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_server_what_is_read_for_tokens_is_found_wherever_a_write_reaches() {
    on_a_server_of("POSTGRE_SQL_DB", "sources", async |place| {
        let mut asked = Asked::of(&place).await;
        let account = place.shop.account.to_hex();
        let key = |table: &str| format!("{account}|sql|{table}");
        let all = ["named_orders", "notes", "totals", "visits"].map(key);
        let mut tokens = BTreeSet::from(all.clone());
        tokens.insert(format!("{account}|elsewhere|orders"));
        asked.keeps = Arc::new(Keeps { tokens, ..Keeps::default() });
        let of = async |table: &str, events: Vec<Event>| {
            let mut tokens = asked.plan(table, events).await.tokens.clone();
            tokens.sort();
            tokens
        };
        assert_eq!(of("orders", update(["name"])).await, ["named_orders", "totals"].map(key));
        assert_eq!(of("customers", vec![Event::Delete]).await, ["named_orders", "totals", "visits"].map(key));
        assert_eq!(of("notes", vec![Event::Insert]).await, ["notes"].map(key));
        assert_eq!(of("visits", update(["name"])).await, ["visits"].map(key));

        // Whatever can be written : all of them.
        let mut plan = Plan::default();
        let around = Around::of(&place.shop.app, &asked.am, &asked.keeps).await;
        around.each(|names, instance, of| names.any(&mut plan, instance, of, Some(&place.server.database)));
        plan.tokens.sort();
        assert_eq!(plan.tokens, all);
        drop(asked);
        place.close().await;
        Vec::new()
    })
    .await;
}
