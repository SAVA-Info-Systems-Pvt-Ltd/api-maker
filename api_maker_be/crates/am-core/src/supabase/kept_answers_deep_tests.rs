//! Kept answers which hold rows of other tables of PostgreSQL ([`crate::cache::MadeOf`]) : whichever API writes one of
//! these, one of API Maker or one of the project, what is answered next is what the database holds by then. The tests need
//! what the ones of `kept_answers_tests.rs` need : else they do nothing.

use bson::{Bson, Document, bson, doc};

use super::races_tests::{self, Caller, Held, unseen};
use super::tests::Shop;
use crate::app::collection;
use crate::consts::{InstanceApiKind as K, text};

/// A visit is of a customer, who lives in a city, of a country. A row goes with the one it refers to.
const TABLES: [&str; 4] = ["countries", "cities", "customers", "visits"];

/// The column of a table which refers to another one, and that one.
fn refers_to(table: &str) -> Option<(&'static str, &'static str)> {
    match table {
        "cities" => Some(("country_id", "countries")),
        "customers" => Some(("city_id", "cities")),
        "visits" => Some(("customer_id", "customers")),
        _ => None,
    }
}

/// Whose answers are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keeping {
    EachTable,
    /// The tables which are asked, and not the ones they refer to.
    OnlyTheAsked,
    TheDatabase,
}

/// A question whose answer holds rows of other tables, or goes by them.
#[derive(Debug)]
struct Question {
    says: &'static str,
    kind: K,
    query: Document,
    body: Bson,
    /// The other tables whose rows it shows.
    of: &'static [&'static str],
}

/// The tables, in the schema of a [`Shop`].
struct Places<'a> {
    shop: &'a Shop,
    secret: Caller<'a>,
}

impl<'a> Places<'a> {
    async fn open(shop: &'a Shop) -> Self {
        let schema = &shop.schema;
        let mut made = TABLES
            .map(|table| {
                let refers = refers_to(table)
                    .map(|(column, other)| format!(", {column} int REFERENCES {schema}.{other} ON DELETE CASCADE"));
                format!("CREATE TABLE {schema}.{table} (id int PRIMARY KEY, name text{});", refers.unwrap_or_default())
            })
            .join("\n");
        made += &format!(
            "CREATE FUNCTION {schema}.renames(what text) RETURNS void LANGUAGE plpgsql SECURITY DEFINER AS $$
             BEGIN EXECUTE format('UPDATE {schema}.%I SET name = ''new'' WHERE id = 1', what); END $$;
             GRANT ALL ON ALL TABLES IN SCHEMA {schema} TO service_role"
        );
        races_tests::made(shop, &made).await;

        let mut schemas: Vec<Document> = Vec::new();
        for table in TABLES {
            let mut properties =
                doc! { "id": { "__type": "number", "isPrimaryKey": true }, "name": { "__type": "string" } };
            if let Some((column, other)) = refers_to(table) {
                properties.insert(column, doc! { "__type": "number", "table": shop.table(other) });
            }
            // The rows of the table which refer to its own ones.
            for other in TABLES {
                if let Some((column, _)) = refers_to(other).filter(|(_, named)| *named == table) {
                    let rows = doc! {
                        "__type": "number", "isVirtualField": true, "table": shop.table(other),
                        "s_columnVirtualLinker": "id", "t_columnVirtualLinker": column,
                    };
                    properties.insert(other, bson!([rows]));
                }
            }
            schemas.push(doc! {
                "user": shop.account, "active": true, "instanceName": "supabase", "databaseName": "postgres",
                "collectionName": shop.table(table), "properties": properties, "calculated": { "primaryKey": "id" },
            });
        }
        shop.store(collection::SCHEMAS, schemas).await;
        Self { shop, secret: Caller::secret(shop) }
    }

    fn questions() -> [Question; 3] {
        let of_a_query = |says, body, of| Question { says, kind: K::Query, query: Document::new(), body, of };
        [
            Question {
                says: "visits with their customers",
                kind: K::GetAll,
                query: doc! { "deep": "customer_id" },
                body: Bson::Undefined,
                of: &["customers"],
            },
            of_a_query(
                "visits, their customers, the cities and the countries of these",
                bson!({ "deep": [{ "s_key": "customer_id", "deep": [{ "s_key": "city_id", "deep": ["country_id"] }] }] }),
                &["customers", "cities", "countries"],
            ),
            of_a_query(
                "visits looked for by the country of the city of their customer",
                bson!({ "find": { "customer_id.city_id.country_id.name": "first" } }),
                &["countries"],
            ),
        ]
    }

    /// The settings of the tables : everybody may call their APIs, and the answers of some are kept.
    async fn keep(&self, keeping: Keeping) {
        let stored = self.shop.app.meta.database().collection::<Document>(collection::INSTANCE_API_SETTINGS);
        stored.delete_many(doc! { "user": self.shop.account }).await.expect("removed");
        let mut settings = Vec::new();
        if keeping == Keeping::TheDatabase {
            settings.push(self.shop.settings(text::DATABASE_SETTINGS));
        } else {
            for table in TABLES.into_iter().chain(["notes"]) {
                let mut of_table = self.shop.settings(&self.shop.table(table));
                of_table.insert("enableCaching", keeping == Keeping::EachTable || table == "visits");
                settings.push(of_table);
            }
        }
        self.shop.store(collection::INSTANCE_API_SETTINGS, settings).await;
        self.shop.is_known().await;
    }

    /// The rows as they are at first : the row 1 is the `first` of each table, and refers to the first one. API Maker is
    /// told nothing.
    async fn fill(&self) {
        let schema = &self.shop.schema;
        let mut rows = format!("TRUNCATE {schema}.countries CASCADE;\n");
        for table in TABLES {
            let refers = refers_to(table).map_or("", |_| ", n");
            rows += &format!(
                "INSERT INTO {schema}.{table} SELECT n, (ARRAY['first', 'second'])[n]{refers} FROM generate_series(1, 2) n;\n"
            );
        }
        unseen(self.shop, &rows).await;
    }

    async fn forget(&self) {
        self.shop.app.answers.remove(&format!("AM:temp:user:{}:*", self.shop.account.to_hex())).await;
    }

    async fn ask(&self, question: &Question) -> String {
        let Question { kind, query, body, .. } = question;
        let visits = self.shop.table("visits");
        let envelope = self.secret.of_table(&visits, true, *kind, query.clone(), body.clone()).await;
        am_value::json::to_string(envelope.get("data").unwrap_or(&Bson::Null))
    }

    /// The row 1 of a table becomes another one, or goes.
    async fn write(&self, by: Write, table: &str) {
        let name = self.shop.table(table);
        match by {
            Write::Api { schema, kind } => {
                let body = match kind {
                    K::UpdateById => bson!({ "name": "new" }),
                    K::QueryDelete => bson!({ "find": { "id": 1 } }),
                    _ => Bson::Undefined,
                };
                self.secret.of_table(&name, schema, kind, Document::new(), body).await;
            }
            Write::Rest { method, target, body } => {
                let (target, body) = (target.replace("TABLE", table), body.replace("TABLE", table));
                let reply = self.shop.rest(method, &target, None, &body).await;
                assert_eq!(reply.status, 204, "{method} {target} : {}", String::from_utf8_lossy(&reply.body));
            }
        }
    }
}

/// Who writes a table.
#[derive(Debug, Clone, Copy)]
enum Write {
    /// An API of API Maker.
    Api { schema: bool, kind: K },
    /// An endpoint of the project.
    Rest { method: &'static str, target: &'static str, body: &'static str },
}

const WRITES: [Write; 7] = [
    Write::Api { schema: false, kind: K::UpdateById },
    Write::Api { schema: true, kind: K::UpdateById },
    Write::Api { schema: false, kind: K::DeleteById },
    Write::Api { schema: true, kind: K::DeleteById },
    Write::Rest { method: "PATCH", target: "TABLE?id=eq.1", body: r#"{"name":"new"}"# },
    Write::Rest { method: "DELETE", target: "TABLE?id=eq.1", body: "" },
    Write::Rest { method: "POST", target: "rpc/renames", body: r#"{"what":"TABLE"}"# },
];

/// Tries something until it is as it is to be, a few times at most. (The tests of the endpoints share a database : whatever is
/// kept of its tables goes when one of them makes a table there.)
async fn holds<T>(shop: &Shop, attempt: impl AsyncFn() -> Result<T, String>) -> T {
    let mut said = String::new();
    for _ in 0..20 {
        match attempt().await {
            Ok(held) => return held,
            Err(why) => said = why,
        }
        shop.is_known().await;
    }
    panic!("{said}");
}

/// An answer, when it is the same as the first one.
fn same<T: PartialEq + std::fmt::Debug>(now: T, first: &T, what: &str) -> Result<T, String> {
    if now == *first { Ok(now) } else { Err(format!("{what} : {now:?}, and it was {first:?}")) }
}

/// Every question whose answer holds rows of another table, and everybody who writes that table : what is answered after
/// the write is what the database holds.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_is_made_anew_once_a_table_whose_rows_it_holds_is_written() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_deep_pg").await else { return };
    let places = Places::open(&shop).await;
    let mut old = Vec::new();
    let mut tried = 0;
    for keeping in [Keeping::EachTable, Keeping::OnlyTheAsked, Keeping::TheDatabase] {
        places.keep(keeping).await;
        for question in Places::questions() {
            for table in question.of {
                for by in WRITES {
                    // (It is kept : a change nobody tells of is not seen.)
                    let first = holds(&shop, async || {
                        places.fill().await;
                        places.forget().await;
                        let first = places.ask(&question).await;
                        unseen(&shop, &format!("UPDATE {} SET name = 'unseen' WHERE id = 1", shop.table(table))).await;
                        same(places.ask(&question).await, &first, &format!("{}, {keeping:?} : kept", question.says))
                    })
                    .await;
                    places.write(by, table).await;
                    let next = places.ask(&question).await;
                    places.forget().await;
                    let truth = places.ask(&question).await;
                    assert_ne!(truth, first, "{} shows the {table}", question.says);
                    tried += 1;
                    if next != truth {
                        old.push(format!("{} : {by:?} of the {table}, {keeping:?}", question.says));
                    }
                }
            }
        }
    }
    shop.close().await;
    assert_eq!(tried, 105);
    assert!(old.is_empty(), "{} of {tried} answers were old : {old:#?}", old.len());
}

/// What is written shows in no row of an answer : it stays. An answer without the rows of the other tables stays too, until
/// the database can have removed rows of its own table with one of theirs.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_stays_while_nothing_it_shows_is_written() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_deep_pg_stays").await else { return };
    let places = Places::open(&shop).await;
    let removal = Write::Api { schema: false, kind: K::DeleteById };
    let update = Write::Api { schema: false, kind: K::UpdateById };
    let nobody = Write::Rest { method: "PATCH", target: "TABLE?id=eq.99", body: r#"{"name":"new"}"# };
    for keeping in [Keeping::EachTable, Keeping::OnlyTheAsked, Keeping::TheDatabase] {
        places.keep(keeping).await;
        for question in Places::questions() {
            holds(&shop, async || {
                places.fill().await;
                places.forget().await;
                let first = places.ask(&question).await;
                for table in question.of {
                    unseen(&shop, &format!("UPDATE {} SET name = 'unseen'", shop.table(table))).await;
                    places.write(nobody, table).await;
                }
                let notes = bson!({ "body": "new" });
                places.secret.of_table(&shop.table("notes"), false, K::UpdateById, Document::new(), notes).await;
                let reply = shop.rest("PATCH", "notes?id=eq.1", None, r#"{"body":"newer"}"#).await;
                assert_eq!(reply.status, 204);
                same(places.ask(&question).await, &first, &format!("{}, {keeping:?}", question.says))
            })
            .await;
        }

        // The visits alone.
        let visits = async || places.secret.rows(&shop.table("visits")).await;
        holds(&shop, async || {
            places.fill().await;
            places.forget().await;
            let first = visits().await;
            assert_eq!(first.len(), 2);
            unseen(&shop, &format!("UPDATE {} SET name = 'unseen'", shop.table("visits"))).await;
            places.write(update, "customers").await;
            same(visits().await, &first, &format!("{keeping:?} : they show no customer"))
        })
        .await;
        // The visits of the customer went with the customer.
        places.write(removal, "customers").await;
        let next = visits().await;
        assert_eq!(next.len(), 1, "{keeping:?} : {next:?}");
        assert_eq!(next[0].get_str("name").ok(), Some("unseen"));

        // No city and no country goes with a visit, though they are told of their customers and cities.
        if keeping != Keeping::OnlyTheAsked {
            for removal in [removal, Write::Api { schema: true, kind: K::DeleteById }] {
                for table in ["cities", "countries"].map(|table| shop.table(table)) {
                    holds(&shop, async || {
                        places.fill().await;
                        places.forget().await;
                        let first = places.secret.rows(&table).await;
                        unseen(&shop, &format!("UPDATE {table} SET name = 'unseen'")).await;
                        places.write(removal, "visits").await;
                        let next = places.secret.rows(&table).await;
                        same(next, &first, &format!("{keeping:?}, {removal:?} : {table}"))
                    })
                    .await;
                }
            }
        }
    }
    shop.close().await;
}

/// A row goes, and the database removes with it the ones which refer to it, the ones which refer to these, and so on : no
/// answer shows them any more, whether answers are kept of their table or not.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_answer_shows_a_row_the_database_removed_with_another_one() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_deep_pg_removed").await else { return };
    let places = Places::open(&shop).await;
    let alone =
        Question { says: "visits alone", kind: K::GetAll, query: Document::new(), body: Bson::Undefined, of: &[] };
    let questions: Vec<Question> = Places::questions().into_iter().chain([alone]).collect();
    let mut old = Vec::new();
    let mut tried = 0;
    for keeping in [Keeping::EachTable, Keeping::OnlyTheAsked, Keeping::TheDatabase] {
        places.keep(keeping).await;
        places.fill().await;
        for table in ["countries", "cities", "customers"] {
            // (Which tables an update reaches is remembered : these are fewer than the ones a removal reaches.)
            places.write(Write::Api { schema: true, kind: K::UpdateById }, table).await;
        }
        for question in &questions {
            // (The answers which show rows of the table itself are the ones of the test above.)
            for table in ["countries", "cities", "customers"].into_iter().filter(|table| !question.of.contains(table)) {
                for (schema, kind) in
                    [(false, K::DeleteById), (true, K::DeleteById), (false, K::QueryDelete), (true, K::QueryDelete)]
                {
                    places.fill().await;
                    places.forget().await;
                    let first = places.ask(question).await;
                    places.write(Write::Api { schema, kind }, table).await;
                    let next = places.ask(question).await;
                    places.forget().await;
                    let truth = places.ask(question).await;
                    assert_ne!(truth, first, "{} : a row went with the one of the {table}", question.says);
                    tried += 1;
                    if next != truth {
                        old.push(format!(
                            "{} : {kind:?} of the {table}, by schema : {schema}, {keeping:?}",
                            question.says
                        ));
                    }
                }
            }
        }

        // Nothing refers from the notes to a country : what is kept of them stays.
        if keeping != Keeping::OnlyTheAsked {
            let notes = async || places.secret.rows(&shop.table("notes")).await;
            holds(&shop, async || {
                places.fill().await;
                places.forget().await;
                let first = notes().await;
                unseen(&shop, &format!("UPDATE {} SET body = 'unseen'", shop.table("notes"))).await;
                places.write(Write::Api { schema: false, kind: K::DeleteById }, "countries").await;
                same(notes().await, &first, &format!("{keeping:?}"))
            })
            .await;
        }
    }
    shop.close().await;
    assert_eq!(tried, 84);
    assert!(old.is_empty(), "{} of {tried} answers were old : {old:#?}", old.len());
}

/// The row of another table is read for an answer, and changes before the answer is kept : it is answered as it was read,
/// and never kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_whose_other_table_changes_while_it_is_read_is_not_kept() {
    let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
    let Some(shop) = Shop::open("kept_deep_pg_races").await else { return };
    let held = Held::open(&shop).await;
    held.with_a_table_which_refers_to_it().await;
    let stored = shop.app.meta.database().collection::<Document>(collection::INSTANCE_API_SETTINGS);
    let mut kept = Vec::new();
    for held_is_kept_too in [true, false] {
        let of_held = doc! { "user": shop.account, "collectionName": &held.table };
        stored.update_one(of_held, doc! { "$set": { "enableCaching": held_is_kept_too } }).await.expect("set");
        shop.app.meta.cache().invalidate(collection::INSTANCE_API_SETTINGS);

        // Nothing changes meanwhile : the answer is kept, a change nobody tells of is not seen.
        let quiet = held.overtaken("refers", async {}).await;
        assert_eq!(quiet, ("old".to_owned(), "old".to_owned()));
        held.change_elsewhere().await;
        assert_eq!(held.ask("refers").await, "old", "kept");

        let mut check = |what: &str, (first, next): (String, String)| {
            assert_eq!(first, "old", "{what} : the row was read before");
            if next != "new" {
                kept.push(format!("{what}, its own answers are kept : {held_is_kept_too}"));
            }
        };
        for schema in [false, true] {
            let by_api = held.overtaken("refers", async {
                let new = bson!({ "body": "new" });
                held.secret.of_table(&held.table, schema, K::UpdateById, Document::new(), new).await;
            });
            check(&format!("a write of the API of the table, by its schema : {schema}"), by_api.await);
        }
        let by_rest = Box::pin(held.overtaken("refers", async {
            let reply = shop.rest("PATCH", "held?id=eq.1", None, r#"{"body":"new"}"#).await;
            assert_eq!(reply.status, 204, "{}", String::from_utf8_lossy(&reply.body));
        }));
        check("a write of /rest/v1", by_rest.await);
        let by_reset = held.overtaken("refers", async {
            held.change_elsewhere().await;
            held.secret.reset_cache_of(&held.table).await;
        });
        check("resetCacheDB", by_reset.await);
    }
    shop.close().await;
    assert!(kept.is_empty(), "the old answer was kept after : {kept:#?}");
}
