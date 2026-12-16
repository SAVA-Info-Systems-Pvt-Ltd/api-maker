//! The Database Installer of the admin panel (`/api/sites/database-installer/:apiPath/*`) : MongoDB, PostgreSQL, MySQL
//! and MariaDB installed in Docker containers on a server of the installation, in one click, then started, stopped,
//! restarted, read and removed from the same page. A database installed this way can become an instance of API Maker
//! at once : its connection string goes into a block of the default secret which API Maker manages, and the instance
//! names that key like any other key of the secret.
//!
//! Everything a person would have to choose is worked out : a name which no database and no instance of the
//! installation has, a port which nothing on the server listens on, a random password, the user and the first database.
//!
//! **The containers are the record.** A database is a container with the labels of [`label`] : what it is (its engine,
//! version, port, user, first database), whose it is (the account) and where its data is. Its password is in the
//! environment of its container, as the image takes it. Nothing else has to agree with it : a database removed by hand
//! is gone from the page too.
//!
//! **Laid out as API Maker Launchpad lays out its own databases** ([`host`]) : on a server of Launchpad's Cloud mode the
//! container is `db_<name>`, its data `/root/docker-data/db_<name>` and it says how to know it answers with the label of
//! Launchpad ; in a folder of Launchpad's Local mode it gets the container and the Docker volume Launchpad would give a
//! database of that name, and its instance is written into the block of the secret Launchpad manages. A file next to the
//! configuration of Launchpad lists these databases ([`host::MANIFEST`]) : Launchpad takes them over from there.
//!
//! An install runs on the server it is for, in the background ([`local`]) : it pulls the image, makes the container, waits
//! for the database to answer, makes the first database and the instance, and puts the default data in it when asked
//! (a small shop, and the custom APIs, login and hooks which use it). Where it stands is kept on Redis, where every
//! server reads it ([`jobs`]) : the panel asks any server.

pub mod host;
pub mod jobs;
pub mod local;
pub mod pages;

use serde::{Deserialize, Serialize};

/// The operations a server does for another on its own engine of Docker (`operationType`) begin with this.
pub const OPERATION_PREFIX: &str = "DB_INSTALLER_";

/// The labels of a container of the installer.
pub mod label {
    #![allow(missing_docs, reason = "the names say what they are")]
    /// `true` on every container of the installer.
    pub const MANAGED: &str = "dev.apimaker.db-installer";
    pub const ID: &str = "dev.apimaker.db-installer.id";
    pub const NAME: &str = "dev.apimaker.db-installer.name";
    pub const ENGINE: &str = "dev.apimaker.db-installer.engine";
    pub const VERSION: &str = "dev.apimaker.db-installer.version";
    pub const PORT: &str = "dev.apimaker.db-installer.port";
    pub const USER: &str = "dev.apimaker.db-installer.user";
    pub const DATABASE: &str = "dev.apimaker.db-installer.database";
    /// The id of the account it belongs to, `root` for the root user.
    pub const ACCOUNT: &str = "dev.apimaker.db-installer.account";
    /// `cloud`, `local-run` or `standalone` ([`super::host::Layout`]).
    pub const LAYOUT: &str = "dev.apimaker.db-installer.layout";
    /// The Docker volume of its data, or the folder of the server.
    pub const STORAGE: &str = "dev.apimaker.db-installer.storage";
    /// `local` : this machine and its containers reach it. `network` : the other servers too.
    pub const REACH: &str = "dev.apimaker.db-installer.reach";
    /// The host its connection strings name.
    pub const HOST: &str = "dev.apimaker.db-installer.host";
    /// MongoDB : `true` when it runs as a replica set of one member, `false` when it runs alone. A MongoDB installed
    /// before this label was a replica set.
    pub const REPLICA_SET: &str = "dev.apimaker.db-installer.replica-set";
    /// Milliseconds since 1970.
    pub const CREATED: &str = "dev.apimaker.db-installer.created";
    /// The email of who installed it.
    pub const BY: &str = "dev.apimaker.db-installer.by";
    /// Docker Compose groups the containers of a project, `docker compose -p <project> ps | logs | stop` reads them.
    pub const COMPOSE_PROJECT: &str = "com.docker.compose.project";
    pub const COMPOSE_SERVICE: &str = "com.docker.compose.service";
    /// What tells Launchpad (Cloud mode) that the service of a container answers.
    pub const LAUNCHPAD_READY: &str = "dev.apimaker.cloud-run.ready";
    /// A container of Launchpad : Cloud mode, Local mode.
    pub const LAUNCHPAD_CLOUD: &str = "dev.apimaker.cloud-run";
    pub const LAUNCHPAD_LOCAL_DATABASE: &str = "dev.apimaker.local-run.database";
    pub const LAUNCHPAD_LOCAL_ENGINE: &str = "dev.apimaker.local-run.engine";
}

/// The account of the databases the root user installs.
pub const ROOT_ACCOUNT: &str = "root";
/// The names no database takes : the services of API Maker itself (Launchpad refuses them too).
const RESERVED_NAMES: [&str; 3] = ["mongodb", "redis", "api_maker"];
/// The first database of a new server, the one Launchpad makes.
pub const DEFAULT_DATABASE: &str = "app_db";
/// The replica set of a MongoDB installed as one (`Spec::replica_set`) : one member, so that transactions and change
/// streams work.
pub const REPLICA_SET: &str = "rs0";
/// The length of a generated password : letters and digits only, nothing to escape in a URL or a shell.
const PASSWORD_LENGTH: usize = 24;

/// A version of an engine : a tag of its official image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    /// What it is called in requests : `17`.
    pub key: &'static str,
    /// What the page shows : `PostgreSQL 17`.
    pub label: &'static str,
    /// Its image : `postgres:17`.
    pub image: &'static str,
    /// The version offered first.
    pub recommended: bool,
}

/// A kind of database the installer installs. The versions are the ones API Maker Launchpad offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Engine {
    /// `postgresql`, as Launchpad names it.
    pub id: &'static str,
    /// `PostgreSQL`.
    pub name: &'static str,
    /// The type of instance of API Maker (`EInstanceType`).
    pub instance_type: &'static str,
    /// One line about it.
    pub tagline: &'static str,
    /// The first port of the server offered : Launchpad's, one above the usual port, which a database installed by
    /// hand often holds.
    pub default_port: u16,
    /// The port in its container.
    pub container_port: u16,
    /// The user API Maker connects with.
    pub default_user: &'static str,
    /// The first name offered.
    pub suggested_name: &'static str,
    /// Its versions, newest first.
    pub versions: &'static [Version],
    /// How long its first start may take, in seconds : it makes its files.
    pub ready_seconds: u64,
    /// Its documentation.
    pub docs: &'static str,
}

/// The engines, in the order of the page.
pub const ENGINES: [Engine; 4] = [
    Engine {
        id: "mongodb",
        name: "MongoDB",
        instance_type: "MONGO_DB",
        tagline: "Document database. Alone, or a one-node replica set for transactions.",
        default_port: 27018,
        container_port: 27017,
        default_user: "root",
        suggested_name: "mongo",
        versions: &[
            Version { key: "8.3", label: "MongoDB 8.3", image: "mongo:8.3", recommended: false },
            Version { key: "8.0", label: "MongoDB 8.0", image: "mongo:8.0", recommended: true },
            Version { key: "7.0", label: "MongoDB 7.0", image: "mongo:7.0", recommended: false },
        ],
        ready_seconds: 240,
        docs: "https://www.mongodb.com/docs/manual/",
    },
    Engine {
        id: "postgresql",
        name: "PostgreSQL",
        instance_type: "POSTGRE_SQL_DB",
        tagline: "The advanced open source relational database.",
        default_port: 5433,
        container_port: 5432,
        default_user: "postgres",
        suggested_name: "postgres",
        versions: &[
            Version { key: "18", label: "PostgreSQL 18", image: "postgres:18", recommended: false },
            Version { key: "17", label: "PostgreSQL 17", image: "postgres:17", recommended: true },
            Version { key: "16", label: "PostgreSQL 16", image: "postgres:16", recommended: false },
            Version { key: "15", label: "PostgreSQL 15", image: "postgres:15", recommended: false },
            Version { key: "14", label: "PostgreSQL 14", image: "postgres:14", recommended: false },
        ],
        ready_seconds: 180,
        docs: "https://www.postgresql.org/docs/",
    },
    Engine {
        id: "mysql",
        name: "MySQL",
        instance_type: "MYSQL_DB",
        tagline: "The most popular open source relational database.",
        default_port: 3307,
        container_port: 3306,
        default_user: "root",
        suggested_name: "mysql",
        versions: &[
            Version { key: "26.7", label: "MySQL 26.7 (Innovation)", image: "mysql:26.7", recommended: false },
            Version { key: "9.7", label: "MySQL 9.7 LTS", image: "mysql:9.7", recommended: false },
            Version { key: "8.4", label: "MySQL 8.4 LTS", image: "mysql:8.4", recommended: true },
        ],
        ready_seconds: 300,
        docs: "https://dev.mysql.com/doc/",
    },
    Engine {
        id: "mariadb",
        name: "MariaDB",
        instance_type: "MARIA_DB",
        tagline: "The community developed fork of MySQL.",
        default_port: 3308,
        container_port: 3306,
        default_user: "root",
        suggested_name: "mariadb",
        versions: &[
            Version { key: "13.0", label: "MariaDB 13.0", image: "mariadb:13.0", recommended: false },
            Version { key: "12.3", label: "MariaDB 12.3 LTS", image: "mariadb:12.3", recommended: false },
            Version { key: "11.8", label: "MariaDB 11.8 LTS", image: "mariadb:11.8", recommended: false },
            Version { key: "11.4", label: "MariaDB 11.4 LTS", image: "mariadb:11.4", recommended: true },
            Version { key: "10.11", label: "MariaDB 10.11 LTS", image: "mariadb:10.11", recommended: false },
            Version { key: "10.6", label: "MariaDB 10.6 LTS", image: "mariadb:10.6", recommended: false },
        ],
        ready_seconds: 180,
        docs: "https://mariadb.com/kb/en/documentation/",
    },
];

/// The engine of an id.
#[must_use]
pub fn engine(id: &str) -> Option<&'static Engine> {
    ENGINES.iter().find(|engine| engine.id == id)
}

/// The engine of a type of instance of API Maker (`MYSQL_DB`).
#[must_use]
pub fn engine_of_instance_type(kind: &str) -> Option<&'static Engine> {
    ENGINES.iter().find(|engine| engine.instance_type == kind)
}

impl Engine {
    /// A version by its key, the recommended one for an empty key.
    #[must_use]
    pub fn version(&self, key: &str) -> Option<&'static Version> {
        self.versions.iter().find(|version| if key.is_empty() { version.recommended } else { version.key == key })
    }

    /// The recommended version.
    #[must_use]
    pub fn recommended(&self) -> &'static Version {
        self.version("").unwrap_or(&self.versions[0])
    }

    /// The variable of its image which holds the password.
    #[must_use]
    pub fn password_env(&self) -> &'static str {
        match self.id {
            "mongodb" => "MONGO_INITDB_ROOT_PASSWORD",
            "postgresql" => "POSTGRES_PASSWORD",
            "mysql" => "MYSQL_ROOT_PASSWORD",
            _ => "MARIADB_ROOT_PASSWORD",
        }
    }
}

// ───────────────────────────── names, passwords ─────────────────────────────

/// Whether a name can be the name of a database : a letter, then letters, digits and `_`, 2 to 40 characters (the rule
/// of Launchpad) ; never a name of API Maker's own services. It names the container, the data and the instance.
///
/// # Errors
///
/// The reason, in words.
pub fn check_name(name: &str) -> Result<(), String> {
    let bytes = name.as_bytes();
    let shaped = (2..=40).contains(&bytes.len())
        && bytes[0].is_ascii_alphabetic()
        && bytes[1..].iter().all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_');
    if !shaped {
        return Err(
            "The name must start with a letter and hold only letters, digits and _ (2 to 40 characters).".to_owned()
        );
    }
    if RESERVED_NAMES.iter().any(|reserved| reserved.eq_ignore_ascii_case(name)) {
        return Err(format!("'{name}' is the name of a service of API Maker. Please choose another name."));
    }
    Ok(())
}

/// Whether a name can be the name of the first database : letters, digits and `_`, a letter or `_` first, up to 30.
///
/// # Errors
///
/// The reason, in words.
pub fn check_database(name: &str) -> Result<(), String> {
    let bytes = name.as_bytes();
    let shaped = (1..=30).contains(&bytes.len())
        && (bytes[0].is_ascii_alphabetic() || bytes[0] == b'_')
        && bytes.iter().all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_');
    if shaped {
        Ok(())
    } else {
        Err("The database name may hold only letters, digits and _ (up to 30 characters).".to_owned())
    }
}

/// The first free name of `base`, `base_2`, `base_3`… : none of `taken` (compared without case).
#[must_use]
pub fn free_name(base: &str, taken: &[String]) -> String {
    let is_taken = |name: &str| {
        taken.iter().any(|other| other.eq_ignore_ascii_case(name))
            || RESERVED_NAMES.iter().any(|reserved| reserved.eq_ignore_ascii_case(name))
    };
    if !is_taken(base) {
        return base.to_owned();
    }
    (2..10_000).map(|number| format!("{base}_{number}")).find(|name| !is_taken(name)).unwrap_or_else(|| base.to_owned())
}

/// Random characters of `alphabet`, every one as likely as the others.
fn random_of(alphabet: &[u8], length: usize) -> String {
    let mut text = String::with_capacity(length);
    let fair = 256 - 256 % alphabet.len();
    while text.len() < length {
        let mut bytes = [0_u8; 32];
        if getrandom::fill(&mut bytes).is_err() {
            for byte in &mut bytes {
                *byte = bson::oid::ObjectId::new().bytes()[11];
            }
        }
        for byte in bytes {
            if usize::from(byte) < fair && text.len() < length {
                text.push(char::from(alphabet[usize::from(byte) % alphabet.len()]));
            }
        }
    }
    text
}

/// A new password : letters and digits.
#[must_use]
pub fn new_password() -> String {
    random_of(b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789", PASSWORD_LENGTH)
}

/// A new id : 8 small letters and digits (an id of Launchpad).
#[must_use]
pub fn new_id() -> String {
    random_of(b"abcdefghijklmnopqrstuvwxyz0123456789", 8)
}

/// The key of the replica set of a MongoDB : what its members prove each other with.
#[must_use]
pub fn new_replica_key() -> String {
    random_of(b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789", 64)
}

// ───────────────────────────── what is installed ─────────────────────────────

/// What a person asked to install, every value settled ([`pages`] fills what was not given).
#[allow(missing_docs, reason = "the names of the fields say what they are")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Spec {
    /// The id, 8 characters.
    pub id: String,
    pub name: String,
    pub engine: String,
    pub version: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub database: String,
    /// `local` or `network`.
    pub reach: String,
    /// The host the connection strings name.
    pub host: String,
    /// The account it belongs to.
    pub account: String,
    /// The email of who installs it.
    pub by: String,
    /// The first collection of a new database of MongoDB (`db.mongo.defaultFirstCollectionName`).
    pub first_collection: String,
    /// Once its instance is made, its first database gets the sample shop and the sample data which uses it
    /// ([`pages::insert_default_data`]).
    pub default_data: bool,
    /// MongoDB : runs as a replica set of one member ([`REPLICA_SET`]), which transactions and change streams need.
    /// `false` : it runs alone (the default).
    pub replica_set: bool,
}

/// A database installed on a server, as the page shows it : never its password.
#[allow(missing_docs, reason = "the names of the fields say what they are")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Installed {
    pub id: String,
    pub name: String,
    pub engine: String,
    pub version: String,
    pub image: String,
    pub container: String,
    pub port: u16,
    pub username: String,
    pub database: String,
    pub account: String,
    pub layout: String,
    pub storage: String,
    pub reach: String,
    pub host: String,
    pub created_at: i64,
    pub by: String,
    /// MongoDB : it runs as a replica set of one member.
    pub replica_set: bool,
    /// `running`, `exited`, `created`, `restarting`, `paused`, `dead` : what Docker says.
    pub state: String,
    /// `Up 2 hours`.
    pub status: String,
    /// The server it is on.
    pub server: String,
    pub server_name: String,
    /// Who manages it : `installer`, or `launchpad` for a database of Launchpad (read only here).
    pub managed_by: String,
}

impl Installed {
    /// The database of a container of the installer : its labels, and what Docker says of it. `None` for a container
    /// whose labels do not describe a database.
    #[must_use]
    pub fn of_labels(labels: &std::collections::HashMap<String, String>, container: &str) -> Option<Self> {
        let text = |name: &str| labels.get(name).cloned().unwrap_or_default();
        if text(label::MANAGED) != "true" {
            return None;
        }
        let engine = text(label::ENGINE);
        self::engine(&engine)?;
        // A MongoDB installed before the label was a replica set.
        let replica_set = engine == "mongodb" && labels.get(label::REPLICA_SET).is_none_or(|value| value == "true");
        Some(Self {
            id: text(label::ID),
            name: text(label::NAME),
            engine,
            version: text(label::VERSION),
            container: container.to_owned(),
            port: text(label::PORT).parse().unwrap_or(0),
            username: text(label::USER),
            database: text(label::DATABASE),
            account: text(label::ACCOUNT),
            layout: text(label::LAYOUT),
            storage: text(label::STORAGE),
            reach: text(label::REACH),
            host: text(label::HOST),
            created_at: text(label::CREATED).parse().unwrap_or(0),
            by: text(label::BY),
            replica_set,
            managed_by: "installer".to_owned(),
            ..Self::default()
        })
    }

    /// Whether the person of `account` (`None` : the root user) may see it and act on it.
    #[must_use]
    pub fn is_of(&self, account: Option<&str>) -> bool {
        account.is_none_or(|account| self.account == account)
    }
}

// ───────────────────────────── connections ─────────────────────────────

/// The options of the URI of a MongoDB : the replica set only when it runs as one.
fn mongo_options(replica_set: bool) -> String {
    if replica_set {
        format!("authSource=admin&replicaSet={REPLICA_SET}&directConnection=true")
    } else {
        "authSource=admin&directConnection=true".to_owned()
    }
}

/// The connection string API Maker connects with : the server, no database (API Maker names the database of every
/// request itself), as Launchpad writes it. `replica_set` : a MongoDB which runs as a replica set.
#[must_use]
pub fn connection_string(engine: &str, user: &str, password: &str, host: &str, port: u16, replica_set: bool) -> String {
    match engine {
        "mongodb" => format!("mongodb://{user}:{password}@{host}:{port}/?{}", mongo_options(replica_set)),
        "postgresql" => format!("postgresql://{user}:{password}@{host}:{port}"),
        "mysql" => format!("mysql://{user}:{password}@{host}:{port}?multipleStatements=true"),
        _ => format!("mariadb://{user}:{password}@{host}:{port}?multipleStatements=true"),
    }
}

/// One way to connect to a database, for the page.
#[allow(missing_docs, reason = "the names of the fields say what they are")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    /// `apimaker`, `uri`, `jdbc`, `cli`, `docker`.
    pub kind: &'static str,
    pub label: String,
    pub value: String,
    /// Whether it holds the password.
    pub secret: bool,
}

/// Every way to connect to a database : what API Maker uses, a URI with the first database, JDBC, its shell inside its
/// container, and the commands of Docker Compose.
#[must_use]
pub fn connections(db: &Installed, password: &str) -> Vec<Connection> {
    let (user, host, port, name, container) = (&db.username, &db.host, db.port, &db.database, &db.container);
    let host = if host.is_empty() { "127.0.0.1" } else { host.as_str() };
    let mut list = vec![Connection {
        kind: "apimaker",
        label: "API Maker (every database of the server)".to_owned(),
        value: connection_string(&db.engine, user, password, host, port, db.replica_set),
        secret: true,
    }];
    match db.engine.as_str() {
        "mongodb" => {
            list.push(Connection {
                kind: "uri",
                label: "MongoDB Compass / mongosh".to_owned(),
                value: format!("mongodb://{user}:{password}@{host}:{port}/{name}?{}", mongo_options(db.replica_set)),
                secret: true,
            });
            list.push(Connection {
                kind: "cli",
                label: "Shell inside the container".to_owned(),
                value: format!("docker exec -it {container} mongosh -u {user} -p '{password}' --authenticationDatabase admin {name}"),
                secret: true,
            });
        }
        "postgresql" => {
            list.push(Connection {
                kind: "uri",
                label: "Connection URI".to_owned(),
                value: format!("postgresql://{user}:{password}@{host}:{port}/{name}"),
                secret: true,
            });
            list.push(Connection {
                kind: "jdbc",
                label: "JDBC".to_owned(),
                value: format!("jdbc:postgresql://{host}:{port}/{name}?user={user}&password={password}"),
                secret: true,
            });
            list.push(Connection {
                kind: "cli",
                label: "psql inside the container".to_owned(),
                value: format!("docker exec -it {container} psql -U {user} -d {name}"),
                secret: false,
            });
        }
        engine => {
            let (scheme, client) = if engine == "mariadb" { ("mariadb", "mariadb") } else { ("mysql", "mysql") };
            list.push(Connection {
                kind: "uri",
                label: "Connection URI".to_owned(),
                value: format!("{scheme}://{user}:{password}@{host}:{port}/{name}"),
                secret: true,
            });
            let jdbc = if engine == "mariadb" {
                format!("jdbc:mariadb://{host}:{port}/{name}?user={user}&password={password}")
            } else {
                format!(
                    "jdbc:mysql://{host}:{port}/{name}?user={user}&password={password}&allowPublicKeyRetrieval=true&useSSL=false"
                )
            };
            list.push(Connection { kind: "jdbc", label: "JDBC".to_owned(), value: jdbc, secret: true });
            list.push(Connection {
                kind: "cli",
                label: format!("{client} inside the container"),
                value: format!("docker exec -it {container} {client} -u{user} -p'{password}' {name}"),
                secret: true,
            });
        }
    }
    list.push(Connection {
        kind: "docker",
        label: "Its logs, with Docker".to_owned(),
        value: format!("docker logs -f --tail 200 {container}"),
        secret: false,
    });
    list
}

// ───────────────────────────── the container ─────────────────────────────

/// What tells MongoDB, PostgreSQL, MySQL and MariaDB answer, inside their containers : a command of `sh`, which reads the
/// password in the environment of the container (never written in a label). Launchpad runs the same command
/// (`dev.apimaker.cloud-run.ready`).
#[must_use]
pub fn ready_command(engine: &Engine) -> String {
    let port = engine.container_port;
    match engine.id {
        "mongodb" => format!(
            "mongosh --quiet --norc --port {port} -u \"$MONGO_INITDB_ROOT_USERNAME\" -p \"$MONGO_INITDB_ROOT_PASSWORD\" --authenticationDatabase admin --eval \"db.hello().isWritablePrimary ? 1 : quit(1)\""
        ),
        "postgresql" => format!("pg_isready -q -h 127.0.0.1 -p {port}"),
        "mysql" => {
            format!("mysqladmin ping -h 127.0.0.1 -P {port} -uroot --password=\"$MYSQL_ROOT_PASSWORD\" --silent")
        }
        _ => format!(
            "mariadb-admin ping -h 127.0.0.1 -P {port} -uroot --password=\"$MARIADB_ROOT_PASSWORD\" --silent || mysqladmin ping -h 127.0.0.1 -P {port} -uroot --password=\"$MARIADB_ROOT_PASSWORD\" --silent"
        ),
    }
}

/// The script of `mongosh` which makes the replica set of a new MongoDB (once, when it runs as one), and prints
/// `AMDB_PRIMARY` once it takes writes. Its first database is made with its first collection then, as API Maker makes a
/// database of MongoDB.
#[must_use]
pub fn mongo_start_script(database: &str, first_collection: &str, replica_set: bool) -> String {
    let initiate = if replica_set {
        format!(
            "try {{ rs.status(); }} catch (e) {{ if (e.codeName !== 'NotYetInitialized') {{ throw e; }} rs.initiate({{_id: '{REPLICA_SET}', members: [{{_id: 0, host: '127.0.0.1:27017'}}]}}); }} "
        )
    } else {
        String::new()
    };
    format!(
        "{initiate}if (db.hello().isWritablePrimary) {{ const d = db.getSiblingDB('{database}'); if (!d.getCollectionNames().length) {{ try {{ d.createCollection('{first_collection}'); }} catch (e) {{ if (e.codeName !== 'NamespaceExists') {{ throw e; }} }} }} print('AMDB_PRIMARY'); }} else {{ print('AMDB_WAIT'); }}"
    )
}

/// The command which runs [`mongo_start_script`] in the container.
#[must_use]
pub fn mongo_start_command(database: &str, first_collection: &str, replica_set: bool) -> String {
    format!(
        "mongosh --quiet --norc --port 27017 -u \"$MONGO_INITDB_ROOT_USERNAME\" -p \"$MONGO_INITDB_ROOT_PASSWORD\" --authenticationDatabase admin --eval \"{}\"",
        mongo_start_script(database, first_collection, replica_set)
    )
}

/// The start of a MongoDB : the key of its replica set (when it runs as one) written where `mongod` reads it, from the
/// environment of the container (`AMDB_REPLICA_KEY`), owned by the user of MongoDB ; the check of the kernel of Launchpad (MongoDB 8 stops
/// on some kernels of Linux 6.19 and newer, it then runs without the caches of its allocator) ; then the start of the
/// image as it does.
const MONGO_ENTRYPOINT: &str = "set -e; if [ -n \"${AMDB_REPLICA_KEY:-}\" ]; then printf '%s' \"$AMDB_REPLICA_KEY\" > /data/amdb.keyfile; chown 999:999 /data/amdb.keyfile; chmod 400 /data/amdb.keyfile; fi; \
if ! out=$(mongod --version 2>&1); then printf '%s\\n' \"$out\" | grep -m1 -iE 'kernel|cannot start' >&2 || true; \
echo \"MongoDB stops at start on Linux $(uname -r) : it runs with GLIBC_TUNABLES=glibc.pthread.rseq=1 (slower) until the kernel is updated\" >&2; \
export GLIBC_TUNABLES=glibc.pthread.rseq=1; fi; exec docker-entrypoint.sh \"$@\"";

/// Where the data of a database goes : a Docker volume, or a folder of the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Storage {
    /// A Docker volume, by its name.
    Volume(String),
    /// A folder of the server.
    Folder(String),
}

impl Storage {
    /// What its label says : the name of the volume, or the folder.
    #[must_use]
    pub fn text(&self) -> &str {
        match self {
            Self::Volume(name) | Self::Folder(name) => name,
        }
    }
}

/// Where a database goes on its server : its container, its data, the addresses its port is published on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// [`host::Layout::name`].
    pub layout: &'static str,
    /// The name of its container.
    pub container: String,
    /// Where its data goes.
    pub storage: Storage,
    /// The addresses of the server its port is published on.
    pub addresses: Vec<String>,
    /// The project of Docker Compose it is grouped under.
    pub project: String,
    /// The service in it.
    pub service: String,
    /// Whether Launchpad (Cloud mode) is told how to know it answers.
    pub launchpad_ready: bool,
}

/// Where the data of an engine is in its container. PostgreSQL 18 keeps it below `/var/lib/postgresql/<major>/docker`
/// and refuses a mount on the place of the versions before.
#[must_use]
pub fn data_target(engine: &Engine, version: &str) -> &'static str {
    match engine.id {
        "mongodb" => "/data/db",
        "postgresql"
            if version
                .split('.')
                .next()
                .and_then(|major| major.parse::<u32>().ok())
                .is_some_and(|major| major >= 18) =>
        {
            "/var/lib/postgresql"
        }
        "postgresql" => "/var/lib/postgresql/data",
        _ => "/var/lib/mysql",
    }
}

/// The body of `POST /containers/create` of a database : its image, environment, command, labels, port, data, and how
/// Docker keeps it (it starts again with the machine unless someone stopped it, small logs).
#[must_use]
pub fn container_config(spec: &Spec, place: &Place, replica_key: &str, now: i64) -> serde_json::Value {
    use serde_json::{Map, Value, json};
    let Some(engine) = engine(&spec.engine) else { return Value::Null };
    let image = engine.version(&spec.version).map_or("", |version| version.image);
    let mut env: Vec<String> = Vec::new();
    let mut cmd: Option<Vec<String>> = None;
    let mut entrypoint: Option<Vec<String>> = None;
    match engine.id {
        "mongodb" => {
            env.push(format!("MONGO_INITDB_ROOT_USERNAME={}", spec.username));
            env.push(format!("MONGO_INITDB_ROOT_PASSWORD={}", spec.password));
            entrypoint = Some(vec!["bash".into(), "-c".into(), MONGO_ENTRYPOINT.into(), "amdb-mongodb".into()]);
            let parts: &[&str] = if spec.replica_set {
                env.push(format!("AMDB_REPLICA_KEY={replica_key}"));
                &[
                    "mongod",
                    "--replSet",
                    REPLICA_SET,
                    "--bind_ip_all",
                    "--port",
                    "27017",
                    "--keyFile",
                    "/data/amdb.keyfile",
                ]
            } else {
                &["mongod", "--bind_ip_all", "--port", "27017"]
            };
            cmd = Some(parts.iter().map(|part| (*part).to_owned()).collect());
        }
        "postgresql" => {
            env.push(format!("POSTGRES_USER={}", spec.username));
            env.push(format!("POSTGRES_PASSWORD={}", spec.password));
            env.push(format!("POSTGRES_DB={}", spec.database));
        }
        "mysql" => {
            env.push(format!("MYSQL_ROOT_PASSWORD={}", spec.password));
            env.push(format!("MYSQL_DATABASE={}", spec.database));
        }
        _ => {
            env.push(format!("MARIADB_ROOT_PASSWORD={}", spec.password));
            env.push(format!("MARIADB_DATABASE={}", spec.database));
            env.push("MARIADB_AUTO_UPGRADE=1".to_owned());
        }
    }
    let mut labels = Map::new();
    let mut put = |name: &str, value: String| {
        labels.insert(name.to_owned(), Value::String(value));
    };
    put(label::MANAGED, "true".to_owned());
    put(label::ID, spec.id.clone());
    put(label::NAME, spec.name.clone());
    put(label::ENGINE, engine.id.to_owned());
    put(label::VERSION, spec.version.clone());
    put(label::PORT, spec.port.to_string());
    put(label::USER, spec.username.clone());
    put(label::DATABASE, spec.database.clone());
    put(label::ACCOUNT, spec.account.clone());
    put(label::LAYOUT, place.layout.to_owned());
    put(label::STORAGE, place.storage.text().to_owned());
    put(label::REACH, spec.reach.clone());
    put(label::HOST, spec.host.clone());
    put(label::CREATED, now.to_string());
    put(label::BY, spec.by.clone());
    if engine.id == "mongodb" {
        put(label::REPLICA_SET, spec.replica_set.to_string());
    }
    put(label::COMPOSE_PROJECT, place.project.clone());
    put(label::COMPOSE_SERVICE, place.service.clone());
    if place.launchpad_ready {
        put(label::LAUNCHPAD_READY, ready_command(engine));
    }
    let port_key = format!("{}/tcp", engine.container_port);
    let bindings: Vec<Value> =
        place.addresses.iter().map(|address| json!({ "HostIp": address, "HostPort": spec.port.to_string() })).collect();
    let target = data_target(engine, &spec.version);
    let mut host = json!({
        "PortBindings": { port_key.clone(): bindings },
        "RestartPolicy": { "Name": "unless-stopped" },
        "LogConfig": { "Type": "json-file", "Config": { "max-size": "10m", "max-file": "3" } },
    });
    match &place.storage {
        Storage::Volume(volume) => {
            host["Mounts"] = json!([{ "Type": "volume", "Source": volume, "Target": target }]);
        }
        // `Binds` makes the folder when it is not there (a mount of the kind `bind` refuses it).
        Storage::Folder(folder) => host["Binds"] = json!([format!("{folder}:{target}")]),
    }
    match engine.id {
        "postgresql" => host["ShmSize"] = json!(268_435_456),
        "mysql" | "mariadb" => host["Ulimits"] = json!([{ "Name": "nofile", "Soft": 65536, "Hard": 65536 }]),
        _ => {}
    }
    let mut config = json!({
        "Image": image,
        "Hostname": place.container.replace('_', "-"),
        "Env": env,
        "Labels": labels,
        "ExposedPorts": { port_key: {} },
        "HostConfig": host,
        "StopTimeout": 30,
    });
    if let Some(entrypoint) = entrypoint {
        config["Entrypoint"] = json!(entrypoint);
    }
    if let Some(cmd) = cmd {
        config["Cmd"] = json!(cmd);
    }
    config
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(engine: &str) -> Spec {
        Spec {
            id: "ab12cd34".into(),
            name: "shop".into(),
            engine: engine.into(),
            version: self::engine(engine).expect("an engine").recommended().key.into(),
            port: 5433,
            username: self::engine(engine).expect("an engine").default_user.into(),
            password: "Secret123".into(),
            database: "app_db".into(),
            reach: "local".into(),
            host: "127.0.0.1".into(),
            account: "65a1b2c3d4e5f6a7b8c9d0e1".into(),
            by: "admin@admin.com".into(),
            first_collection: "items".into(),
            default_data: false,
            replica_set: false,
        }
    }

    fn place() -> Place {
        Place {
            layout: "standalone",
            container: "db_shop".into(),
            storage: Storage::Volume("db_shop_data".into()),
            addresses: vec!["127.0.0.1".into(), "172.17.0.1".into()],
            project: "amdb_shop".into(),
            service: "db_shop".into(),
            launchpad_ready: false,
        }
    }

    #[test]
    fn names_follow_the_rules_of_launchpad() {
        assert!(check_name("shop").is_ok());
        assert!(check_name("Shop_2").is_ok());
        assert!(check_name("s").is_err());
        assert!(check_name("2shop").is_err());
        assert!(check_name("my-db").is_err());
        assert!(check_name(&"a".repeat(41)).is_err());
        assert!(check_name("MongoDB").is_err(), "the name of API Maker's own MongoDB");
        assert!(check_database("app_db").is_ok());
        assert!(check_database("_x").is_ok());
        assert!(check_database("app-db").is_err());
        assert!(check_database("").is_err());
    }

    #[test]
    fn a_free_name_is_found_after_the_taken_ones() {
        let taken = vec!["postgres".to_owned(), "Postgres_2".to_owned()];
        assert_eq!(free_name("postgres", &taken), "postgres_3");
        assert_eq!(free_name("mysql", &taken), "mysql");
        assert_eq!(free_name("redis", &[]), "redis_2", "a reserved name is never offered");
    }

    #[test]
    fn passwords_and_ids_are_random_letters_and_digits() {
        let (a, b) = (new_password(), new_password());
        assert_eq!(a.len(), PASSWORD_LENGTH);
        assert_ne!(a, b);
        assert!(a.bytes().all(|byte| byte.is_ascii_alphanumeric()));
        let id = new_id();
        assert_eq!(id.len(), 8);
        assert!(id.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()));
    }

    #[test]
    fn every_engine_has_one_recommended_version_and_the_types_of_api_maker() {
        for engine in &ENGINES {
            assert_eq!(engine.versions.iter().filter(|version| version.recommended).count(), 1, "{}", engine.id);
            assert_eq!(engine_of_instance_type(engine.instance_type).map(|found| found.id), Some(engine.id));
            assert!(engine.versions.iter().all(|version| version.image.contains(':')));
        }
        assert!(self::engine("cassandra").is_none());
        assert_eq!(
            self::engine("postgresql").and_then(|engine| engine.version("16")).map(|v| v.image),
            Some("postgres:16")
        );
    }

    #[test]
    fn connection_strings_are_the_ones_of_launchpad() {
        assert_eq!(
            connection_string("mongodb", "root", "pw", "127.0.0.1", 27018, true),
            "mongodb://root:pw@127.0.0.1:27018/?authSource=admin&replicaSet=rs0&directConnection=true"
        );
        assert_eq!(
            connection_string("mongodb", "root", "pw", "127.0.0.1", 27018, false),
            "mongodb://root:pw@127.0.0.1:27018/?authSource=admin&directConnection=true"
        );
        assert_eq!(
            connection_string("postgresql", "postgres", "pw", "h", 5433, false),
            "postgresql://postgres:pw@h:5433"
        );
        assert_eq!(
            connection_string("mysql", "root", "pw", "h", 3307, false),
            "mysql://root:pw@h:3307?multipleStatements=true"
        );
        assert_eq!(
            connection_string("mariadb", "root", "pw", "h", 3308, false),
            "mariadb://root:pw@h:3308?multipleStatements=true"
        );
    }

    #[test]
    fn the_container_of_postgresql_publishes_its_port_and_keeps_its_data() {
        let config = container_config(&spec("postgresql"), &place(), "", 1_700_000_000_000);
        assert_eq!(config["Image"], "postgres:17");
        let env: Vec<String> = serde_json::from_value(config["Env"].clone()).expect("env");
        assert!(env.contains(&"POSTGRES_PASSWORD=Secret123".to_owned()));
        assert!(env.contains(&"POSTGRES_DB=app_db".to_owned()));
        assert_eq!(config["HostConfig"]["PortBindings"]["5432/tcp"][1]["HostIp"], "172.17.0.1");
        assert_eq!(config["HostConfig"]["PortBindings"]["5432/tcp"][0]["HostPort"], "5433");
        assert_eq!(config["HostConfig"]["Mounts"][0]["Source"], "db_shop_data");
        assert_eq!(config["HostConfig"]["Mounts"][0]["Target"], "/var/lib/postgresql/data");
        assert_eq!(config["HostConfig"]["RestartPolicy"]["Name"], "unless-stopped");
        assert_eq!(config["Labels"][label::ENGINE], "postgresql");
        assert_eq!(config["Labels"][label::COMPOSE_PROJECT], "amdb_shop");
        assert!(config["Labels"].get(label::LAUNCHPAD_READY).is_none());
        let labels = serde_json::to_string(&config["Labels"]).expect("labels");
        assert!(!labels.contains("Secret123"), "no label holds the password");
    }

    #[test]
    fn postgresql_18_and_a_folder_of_the_server_of_launchpad() {
        let mut spec = spec("postgresql");
        spec.version = "18".into();
        let mut place = place();
        place.storage = Storage::Folder("/root/docker-data/db_shop".into());
        place.launchpad_ready = true;
        let config = container_config(&spec, &place, "", 0);
        assert_eq!(config["HostConfig"]["Binds"][0], "/root/docker-data/db_shop:/var/lib/postgresql");
        assert_eq!(config["Labels"][label::LAUNCHPAD_READY], "pg_isready -q -h 127.0.0.1 -p 5432");
    }

    #[test]
    fn mongodb_runs_as_a_replica_set_of_one_member_when_asked() {
        let mut spec = spec("mongodb");
        spec.replica_set = true;
        let config = container_config(&spec, &place(), "KEY", 0);
        let cmd: Vec<String> = serde_json::from_value(config["Cmd"].clone()).expect("cmd");
        assert_eq!(cmd[..3], ["mongod".to_owned(), "--replSet".to_owned(), "rs0".to_owned()]);
        assert!(cmd.contains(&"--keyFile".to_owned()));
        assert_eq!(config["Entrypoint"][0], "bash");
        assert_eq!(config["Labels"][label::REPLICA_SET], "true");
        let env: Vec<String> = serde_json::from_value(config["Env"].clone()).expect("env");
        assert!(env.contains(&"AMDB_REPLICA_KEY=KEY".to_owned()));
        assert_eq!(config["HostConfig"]["Mounts"][0]["Target"], "/data/db");
        let script = mongo_start_script("app_db", "items", true);
        assert!(
            script.contains("rs.initiate")
                && script.contains("getSiblingDB('app_db')")
                && script.contains("AMDB_PRIMARY")
        );
        assert!(!script.contains('"') && !script.contains('$'), "the script goes inside double quotes of sh");
    }

    #[test]
    fn mongodb_runs_alone_by_default() {
        let config = container_config(&spec("mongodb"), &place(), "KEY", 0);
        let cmd: Vec<String> = serde_json::from_value(config["Cmd"].clone()).expect("cmd");
        assert_eq!(cmd, ["mongod", "--bind_ip_all", "--port", "27017"]);
        assert_eq!(config["Entrypoint"][0], "bash", "the check of the kernel stays");
        assert_eq!(config["Labels"][label::REPLICA_SET], "false");
        let env: Vec<String> = serde_json::from_value(config["Env"].clone()).expect("env");
        assert!(!env.iter().any(|entry| entry.starts_with("AMDB_REPLICA_KEY=")), "no key without a replica set");
        let script = mongo_start_script("app_db", "items", false);
        assert!(
            !script.contains("rs.") && script.contains("getSiblingDB('app_db')") && script.contains("AMDB_PRIMARY")
        );
        assert!(!script.contains('"') && !script.contains('$'), "the script goes inside double quotes of sh");
        // Read back : alone ; a MongoDB of before the label : a replica set.
        let mut labels: std::collections::HashMap<String, String> =
            serde_json::from_value(config["Labels"].clone()).expect("labels");
        assert!(!Installed::of_labels(&labels, "db_shop").expect("a database").replica_set);
        labels.remove(label::REPLICA_SET);
        assert!(Installed::of_labels(&labels, "db_shop").expect("a database").replica_set);
        assert!(container_config(&spec("postgresql"), &place(), "", 0)["Labels"].get(label::REPLICA_SET).is_none());
    }

    #[test]
    fn mysql_and_mariadb_get_their_variables_and_more_open_files() {
        let mysql = container_config(&spec("mysql"), &place(), "", 0);
        let env: Vec<String> = serde_json::from_value(mysql["Env"].clone()).expect("env");
        assert!(env.contains(&"MYSQL_DATABASE=app_db".to_owned()));
        assert_eq!(mysql["HostConfig"]["Ulimits"][0]["Soft"], 65536);
        let mariadb = container_config(&spec("mariadb"), &place(), "", 0);
        let env: Vec<String> = serde_json::from_value(mariadb["Env"].clone()).expect("env");
        assert!(env.contains(&"MARIADB_ROOT_PASSWORD=Secret123".to_owned()));
        assert!(ready_command(engine("mariadb").expect("mariadb")).contains("$MARIADB_ROOT_PASSWORD"));
    }

    #[test]
    fn a_container_is_read_back_from_its_labels() {
        let config = container_config(&spec("mysql"), &place(), "", 42);
        let labels: std::collections::HashMap<String, String> =
            serde_json::from_value(config["Labels"].clone()).expect("labels");
        let installed = Installed::of_labels(&labels, "db_shop").expect("a database");
        assert_eq!((installed.name.as_str(), installed.engine.as_str(), installed.port), ("shop", "mysql", 5433));
        assert_eq!((installed.created_at, installed.layout.as_str()), (42, "standalone"));
        assert!(installed.is_of(Some("65a1b2c3d4e5f6a7b8c9d0e1")));
        assert!(installed.is_of(None), "the root user sees every database");
        assert!(!installed.is_of(Some("another")));
        assert!(Installed::of_labels(&std::collections::HashMap::new(), "x").is_none());
    }

    #[test]
    fn the_connections_of_the_page_name_the_container_and_the_first_database() {
        let db = Installed {
            name: "shop".into(),
            engine: "postgresql".into(),
            container: "db_shop".into(),
            port: 5433,
            username: "postgres".into(),
            database: "app_db".into(),
            host: "127.0.0.1".into(),
            ..Installed::default()
        };
        let list = connections(&db, "pw");
        assert_eq!(list[0].value, "postgresql://postgres:pw@127.0.0.1:5433");
        assert_eq!(list[1].value, "postgresql://postgres:pw@127.0.0.1:5433/app_db");
        assert!(list.iter().any(|connection| connection.value == "docker exec -it db_shop psql -U postgres -d app_db"));
        assert!(list.iter().all(|connection| connection.secret == connection.value.contains("pw")));
    }
}
