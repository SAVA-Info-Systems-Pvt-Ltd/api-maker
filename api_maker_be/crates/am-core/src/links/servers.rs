//! Where an instance is : two instances of an account can be on one server, and a connection string can name the database its
//! connections are to. And what its tables go by where their answers are kept.
//!
//! All of it is asked for by each request which reads or writes a table, and is worked out once ([`Instance`]).

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, Weak};

use am_ddl::Kind;
use bson::Document;
use bson::oid::ObjectId;
use parking_lot::{Mutex, RwLock};

use super::Table;
use crate::FastMap;
use crate::app::App;
use crate::cache::{Counter, Place, one_name};
use crate::request::Common;

/// From how many instances on the ones are looked for whose documents are gone, and again once there are twice as many as were
/// left.
const MANY: usize = 256;
/// How many tables of an instance are known. (They come from requests.)
const MOST_TABLES: usize = 2_000;

/// The number of something which is worked out : no other thing has it, nor has it the same thing worked out once more.
fn next_number() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed)
}

/// What follows from an instance of an account, as a request knows it.
///
/// It goes by the documents, not by the name of the instance : a request which began before one of them was changed knows the
/// ones of before, and what follows from these says nothing to the next request.
#[derive(Debug)]
pub(crate) struct Instance {
    pub(crate) number: u64,
    pub(crate) server: Server,
    /// Where its tables are.
    pub(super) place: Place,
    /// What its connections are made with, once somebody asked for that.
    pub(super) connects: OnceLock<Connects>,
    /// The instances which are on its server, and how many changes of instances were heard of before they were looked for.
    pub(super) together: Mutex<Option<(u64, Together)>>,
    /// By the names requests have for them.
    tables: RwLock<FastMap<u128, Arc<TableOf>>>,
}

/// The instances of an account which are on one server, each with where its tables are.
pub(crate) type Together = Arc<[(String, Place)]>;

/// What connections are made with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Connects {
    /// The number of the connection string : whoever has the same one uses the same connections.
    pub(super) number: u64,
    /// The database it names : a connection begins there.
    pub(super) database: Option<String>,
}

/// A table, as a request names it.
#[derive(Debug)]
pub(crate) struct TableOf {
    pub(crate) number: u64,
    pub(crate) place: Place,
    /// The database it is in, whatever the request calls that.
    pub(crate) database: String,
    /// Its name for whoever knows how the tables hang together.
    pub(crate) table: Table,
    /// What the keys of its answers start with.
    pub(crate) key: String,
    /// The counters these fall under.
    pub(crate) counters: Arc<[Counter]>,
}

impl Instance {
    fn of(app: &App, common: &Common, instance: &Document, place: Place) -> Self {
        Self {
            number: next_number(),
            server: Server::of(app, common, instance),
            place,
            connects: OnceLock::new(),
            together: Mutex::default(),
            tables: RwLock::default(),
        }
    }

    /// A table which a request for this instance names.
    pub(super) fn table(&self, database: &str, name: &str) -> Arc<TableOf> {
        let number = crate::number_of(&(database, name));
        if let Some(known) = self.tables.read().get(&number) {
            return Arc::clone(known);
        }
        let real = self.server.database(database);
        let table = Arc::new(TableOf {
            number: next_number(),
            key: self.place.key(database, name),
            counters: self.place.counters(real, name).into(),
            place: self.place.clone(),
            database: real.to_owned(),
            table: (real.to_lowercase(), one_name(name)),
        });
        let mut tables = self.tables.write();
        if tables.len() >= MOST_TABLES {
            tables.clear();
        }
        Arc::clone(tables.entry(number).or_insert(table))
    }
}

/// What this process knows of the instances it has requests for, by the documents that follows from.
#[derive(Debug, Default)]
pub(super) struct Instances {
    known: RwLock<FastMap<Documents, Known>>,
    /// How many were left when the ones were looked for last whose documents are gone.
    left: AtomicUsize,
}

/// The account, and where in memory the documents of the instance and of the secret are. (A reference which counts for nothing
/// keeps their place : no other document gets there as long as something is known of these.)
type Documents = (Option<ObjectId>, usize, usize);

#[derive(Debug)]
struct Known {
    of: (Weak<Document>, Option<Weak<Document>>),
    instance: Arc<Instance>,
}

impl Known {
    /// Whether a request can still come which has these documents.
    fn is_in_use(&self) -> bool {
        let (instance, secret) = &self.of;
        instance.strong_count() > 0 && secret.as_ref().is_none_or(|secret| secret.strong_count() > 0)
    }
}

impl Instances {
    /// What follows from an instance as an account has it.
    pub(super) fn of(&self, app: &App, common: &Common, instance: &Arc<Document>) -> Arc<Instance> {
        let secret = common.secret.as_ref();
        let user = common.user_id();
        let key = (user, Arc::as_ptr(instance) as usize, secret.map_or(0, |secret| Arc::as_ptr(secret) as usize));
        if let Some(known) = self.known.read().get(&key) {
            return Arc::clone(&known.instance);
        }
        let account = user.map(|user| user.to_hex()).unwrap_or_default();
        let place = Place::new(&account, instance.get_str("name").unwrap_or_default());
        let made = Arc::new(Instance::of(app, common, instance, place));
        let mut all = self.known.write();
        if all.len() >= MANY.max(2 * self.left.load(Ordering::Relaxed)) {
            all.retain(|_, known| known.is_in_use());
            self.left.store(all.len(), Ordering::Relaxed);
        }
        let of = (Arc::downgrade(instance), secret.map(Arc::downgrade));
        Arc::clone(&all.entry(key).or_insert(Known { of, instance: made }).instance)
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.known.read().len()
    }
}

/// Where the server of an instance is.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Server {
    pub(super) kind: Option<Kind>,
    /// The addresses it answers at.
    addresses: BTreeSet<String>,
    /// PostgreSQL : the database its connection string names, which a request works on that names none.
    database: Option<String>,
}

impl Server {
    /// The server of an instance of an account. No driver is loaded for it.
    pub(super) fn of(app: &App, common: &Common, instance: &Document) -> Self {
        let kind = kind_of(instance);
        let Ok(named) = crate::engine::secret_of(app, common, instance, "connectionString") else {
            return Self { kind, ..Self::default() };
        };
        let database = (kind == Some(Kind::PostgreSql)).then(|| crate::engine::postgres::database_named_by(&named));
        let addresses = kind.map(|kind| addresses_of(kind, &named)).unwrap_or_default();
        Self { kind, addresses, database: database.flatten() }
    }

    /// The database a request works on which asks for this one.
    pub(crate) fn database<'a>(&'a self, asked: &'a str) -> &'a str {
        if asked.is_empty() { self.database.as_deref().unwrap_or(asked) } else { asked }
    }

    /// Whether a connection string names an address of it.
    pub(crate) fn is_at(&self, connection_string: &str) -> bool {
        let there = self.kind.map(|kind| addresses_of(kind, connection_string)).unwrap_or_default();
        !self.addresses.is_disjoint(&there)
    }

    /// Whether both are the same server.
    pub(super) fn is(&self, other: &Self) -> bool {
        let family = |server: &Self| server.kind.map(|kind| if kind.is_mysql() { Kind::MySql } else { kind });
        family(self) == family(other) && !self.addresses.is_disjoint(&other.addresses)
    }
}

/// The kind of database of an instance.
pub(super) fn kind_of(instance: &Document) -> Option<Kind> {
    instance.get_str("type").ok().and_then(Kind::of)
}

/// The addresses a connection string names, each written one way : `localhost:3306`.
fn addresses_of(kind: Kind, connection_string: &str) -> BTreeSet<String> {
    let port = match kind {
        Kind::MongoDb => "27017",
        Kind::MySql | Kind::MariaDb => "3306",
        Kind::PostgreSql => "5432",
    };
    let text = connection_string.trim().to_lowercase();
    if let Some((scheme, rest)) = text.split_once("://") {
        // (A password can hold anything, a `/` too : the hosts are after the last `@`.)
        let hosts = rest.rsplit_once('@').map_or(rest, |(_, hosts)| hosts);
        let hosts = &hosts[..hosts.find(['/', '?', ';']).unwrap_or(hosts.len())];
        if scheme.ends_with("+srv") {
            return BTreeSet::from([format!("srv:{hosts}")]);
        }
        return hosts.split(',').filter(|host| !host.is_empty()).map(|host| address(host, port)).collect();
    }
    // `host=localhost port=5432`
    let value = |wanted: &str| {
        let mut pairs = text.split_whitespace().filter_map(|pair| pair.split_once('='));
        pairs.find(|(name, _)| *name == wanted).map(|(_, value)| value.trim_matches('\''))
    };
    let port = value("port").unwrap_or(port);
    value("host").into_iter().map(|host| address(host, port)).collect()
}

/// `host:port`, with the port when it says none, and one name for this machine.
fn address(host: &str, port: &str) -> String {
    let (host, port) = match host.rsplit_once(':') {
        // (`::1`, an address without a port. One with it is `[::1]:5432`.)
        Some((before, _)) if before.contains(':') && !before.ends_with(']') => (host, port),
        Some((before, own)) => (before, own),
        None => (host, port),
    };
    let host = host.trim_matches(['[', ']']);
    let host = if matches!(host, "127.0.0.1" | "::1" | "0.0.0.0" | "") { "localhost" } else { host };
    format!("{host}:{port}")
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;
    use crate::cache::place_of;
    use crate::request::AmData;

    /// An instance of PostgreSQL whose connection string names a database.
    fn shop(database: &str) -> Arc<Document> {
        let server = format!("postgres://a:b@localhost/{database}");
        Arc::new(doc! { "name": "shop", "type": "POSTGRE_SQL_DB", "connectionStringForTesting": server })
    }

    /// A request for a table of an instance.
    fn request(user: ObjectId, instance: &Arc<Document>, secret: Option<&Arc<Document>>) -> AmData {
        let mut common = Common::of_account(Arc::new(doc! { "_id": user, "apiPath": "acme" }));
        common.secret = secret.cloned();
        common.base_params = doc! {
            "instanceName": "shop", "dbEnvironment": "main", "dbUser": "Main", "collection": "public.Orders",
        };
        AmData {
            common,
            kind: crate::consts::InstanceApi { kind: crate::consts::InstanceApiKind::Query, schema: false },
            schema: None,
            instance: Arc::clone(instance),
            engine: Arc::new(crate::engine::mongo::MongoDb::default()),
            deep_errors: Vec::new(),
            to_caller: false,
            to_code: false,
            rendered: None,
            fills: crate::instance::fills::Fills::default(),
        }
    }

    #[tokio::test]
    async fn what_follows_from_an_instance_goes_by_its_documents() {
        let (app, _root) = crate::testing::app_with(&[]).await;
        let (user, instance, secret) = (ObjectId::new(), shop("first"), Arc::new(doc! { "name": "Default" }));
        let of = |user: ObjectId, instance: &Arc<Document>, secret: Option<&Arc<Document>>| {
            app.links.instance(&app, &request(user, instance, secret))
        };
        let first = of(user, &instance, Some(&secret));
        assert!(Arc::ptr_eq(&first, &of(user, &instance, Some(&secret))), "it is worked out once");
        // The one the connection string names is for who asks for none.
        assert_eq!((first.server.database(""), first.server.database("asked")), ("first", "asked"));
        // One which was saved is another one, whether it says something else or not.
        let as_it_was = Arc::new(instance.as_ref().clone());
        for (what, other) in [
            ("another instance", of(user, &shop("second"), Some(&secret))),
            ("an instance as it was", of(user, &as_it_was, Some(&secret))),
            ("another secret", of(user, &instance, Some(&Arc::new(doc! { "name": "Default" })))),
            ("no secret", of(user, &instance, None)),
            ("another account", of(ObjectId::new(), &instance, Some(&secret))),
        ] {
            assert!(!Arc::ptr_eq(&first, &other) && first.number != other.number, "{what}");
        }
        assert!(Arc::ptr_eq(&first, &of(user, &instance, Some(&secret))));

        // What follows from a document which is gone goes once there are many, and is never taken for the one of another.
        for at in 0..3 * MANY {
            let database = format!("db{at}");
            assert_eq!(of(user, &shop(&database), None).server.database(""), database);
            assert!(app.links.instances.len() <= MANY, "{at}");
        }
        // The ones in use stay, however many there are.
        let many: Vec<Arc<Document>> = (0..3 * MANY).map(|at| shop(&format!("db{at}"))).collect();
        let known: Vec<Arc<Instance>> = many.iter().map(|instance| of(user, instance, None)).collect();
        for (instance, known) in many.iter().zip(&known) {
            assert!(Arc::ptr_eq(known, &of(user, instance, None)));
        }
        assert!(Arc::ptr_eq(&first, &of(user, &instance, Some(&secret))));
        drop(many);
        for at in 0..4 * MANY {
            of(user, &shop(&format!("db{at}")), None);
        }
        assert!(app.links.instances.len() <= 6 * MANY, "{}", app.links.instances.len());
    }

    #[tokio::test]
    async fn a_table_goes_by_the_names_a_request_has_for_it() {
        let (app, _root) = crate::testing::app_with(&[]).await;
        let (user, instance) = (ObjectId::new(), shop("Real"));
        let plain = request(user, &instance, None);
        let own = app.links.own_table(&app, &plain);
        assert!(Arc::ptr_eq(&own, &app.links.table(&app, &plain, "Main", "public.Orders")));
        // The key has the names as they are asked by, the counters the ones of the server.
        assert_eq!(own.key, format!("AM:temp:user:{}:instance-api:shop:Main:public.Orders", user.to_hex()));
        assert_eq!((own.database.as_str(), &own.table), ("Main", &("main".to_owned(), "orders".to_owned())));
        assert_eq!(own.counters.to_vec(), place_of(&plain).counters("Main", "public.Orders"));
        // One which names no database is of the one the connection string names.
        assert_eq!(app.links.table(&app, &plain, "", "Orders").table, ("real".to_owned(), "orders".to_owned()));
        for (database, name) in [("Main", "Orders"), ("Mainpublic", ".Orders"), ("other", "public.Orders")] {
            let other = app.links.table(&app, &plain, database, name);
            assert!(own.number != other.number && own.key != other.key, "{database} {name}");
        }

        assert_eq!((&own.place, &app.links.place(&app, &plain)), (&place_of(&plain), &place_of(&plain)));

        // The names come from requests : there is an end to them.
        for at in 0..MOST_TABLES + 10 {
            let name = format!("t{at}");
            assert_eq!(app.links.table(&app, &plain, "Main", &name).table.1, name);
        }
        assert!(app.links.instance(&app, &plain).tables.read().len() <= MOST_TABLES);
        assert_eq!(app.links.own_table(&app, &plain).key, own.key);
    }

    #[test]
    fn a_connection_string_names_its_server_one_way() {
        let of = |kind: Kind, text: &str| addresses_of(kind, text).into_iter().collect::<Vec<_>>();
        for (kind, text, wanted) in [
            (Kind::MySql, "mysql://root:p@ss/w#rd@127.0.0.1:3307/inventory?charset=utf8mb4", vec!["localhost:3307"]),
            (Kind::MariaDb, "mysql://root@LOCALHOST", vec!["localhost:3306"]),
            (Kind::PostgreSql, "postgres://a:b@Db.Example.com/shop", vec!["db.example.com:5432"]),
            (Kind::PostgreSql, "postgresql://a:b@[::1]:5433/shop", vec!["localhost:5433"]),
            (Kind::PostgreSql, "host=localhost port=5433 dbname=shop", vec!["localhost:5433"]),
            (Kind::MongoDb, "mongodb://a:b@one:27018,two/?replicaSet=rs0", vec!["one:27018", "two:27017"]),
            (Kind::MongoDb, "mongodb+srv://a:b@cluster0.abc.mongodb.net/shop", vec!["srv:cluster0.abc.mongodb.net"]),
            (Kind::MySql, "nonsense", vec![]),
        ] {
            assert_eq!(of(kind, text), wanted, "{text}");
        }
    }

    #[test]
    fn two_servers_are_one_when_an_address_is() {
        let server =
            |kind: Kind, text: &str| Server { kind: Some(kind), addresses: addresses_of(kind, text), database: None };
        let one = server(Kind::MySql, "mysql://a@localhost");
        assert!(one.is(&server(Kind::MariaDb, "mysql://b@127.0.0.1:3306/other")));
        assert!(!one.is(&server(Kind::MySql, "mysql://a@localhost:3307")));
        assert!(!one.is(&server(Kind::PostgreSql, "postgres://a@localhost:3306")));
        // One whose connection string says nothing is no other one.
        assert!(!server(Kind::MySql, "?").is(&server(Kind::MySql, "?")));
        let members = server(Kind::MongoDb, "mongodb://a:1,b:2/?replicaSet=x");
        assert!(members.is(&server(Kind::MongoDb, "mongodb://b:2")));
        assert!(members.is_at("mongodb://c:3,b:2/shop") && !members.is_at("mongodb://c:3") && !members.is_at("?"));
        assert!(!members.is(&server(Kind::MongoDb, "mongodb://c:2")));
        let named = Server { database: Some("real".to_owned()), ..Server::default() };
        assert_eq!((named.database(""), named.database("asked"), one.database("")), ("real", "asked", ""));
    }
}
