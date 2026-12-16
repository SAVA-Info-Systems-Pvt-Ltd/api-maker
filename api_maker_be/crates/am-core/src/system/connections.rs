//! `IS_VALID_CONNECTION_STRING` (`isValidConnectionString`) : whether the connection string of an instance which
//! is being made connects (`sys.system.isValidConnectionString`, and the test of a connection in the admin panel).

use std::sync::Arc;

use bson::{Bson, Document, doc};

use super::tables::{Named, request_of_table};
use crate::app::App;
use crate::consts::{InstanceApi, InstanceApiKind};
use crate::error::{Outcome, Thrown};
use crate::request::{ApiRequest, Common};

/// What `e.message` gives when an error says nothing.
const NOTHING_SAID: &str = "Unable to connect to the database.";

/// Each item of the body (`{ instanceType, connectionString }`) is tried : a connection is made to its server, outside
/// the pools, and closed. The output is `{ success, data }` for each, with the message of the error of a connection
/// which was not made, or of a kind of database an instance can not be.
///
/// # Errors
///
/// What stops the request itself.
pub(super) async fn valid(app: &Arc<App>, request: &ApiRequest, am: &mut Common) -> Outcome<Bson> {
    let (items, many) = match &request.body {
        Bson::Array(items) => (items.clone(), true),
        one => (vec![one.clone()], false),
    };
    let mut outputs = Vec::with_capacity(items.len());
    for item in &items {
        let empty = Document::new();
        let item = item.as_document().unwrap_or(&empty);
        let given = |name: &str| item.get(name).cloned().unwrap_or(Bson::Undefined);
        let kind = given("instanceType");
        // The instance which is tried out carries its connection string as it is.
        let name = format!("test-instance-{}", random_digits());
        let instance = doc! {
            "type": kind,
            "name": &name,
            "connectionStringForTesting": given("connectionString"),
            "maxPoolConnections": 10_000,
        };
        let output = match app.engines.of_instance(&instance).cloned() {
            // A kind of database without a driver : nothing is tried, the instance can not be of it.
            None => doc! { "success": false, "data": false, "error": other_kind() },
            Some(engine) => {
                let names = Named { instance: name, database: String::new(), table: String::new() };
                let kind = InstanceApi { kind: InstanceApiKind::GetAll, schema: false };
                let of_instance = request_of_table(am, names, Arc::new(instance), Arc::clone(&engine), kind, None);
                match engine.try_connection(app, &of_instance).await {
                    Ok(()) => doc! { "success": true, "data": true },
                    Err(Thrown::NotDone(what)) => return Err(Thrown::NotDone(what)),
                    Err(thrown) => doc! { "success": false, "data": false, "error": message_of(&thrown) },
                }
            }
        };
        outputs.push(Bson::Document(output));
    }
    Ok(if many { Bson::Array(outputs) } else { outputs.into_iter().next().unwrap_or(Bson::Undefined) })
}

/// `e.message || 'Unable to connect to the database.'` : a list of errors has no message.
fn message_of(thrown: &Thrown) -> String {
    match thrown {
        Thrown::Exception(exception) if !exception.message.is_empty() => exception.message.clone(),
        _ => NOTHING_SAID.to_owned(),
    }
}

/// What is said of a kind of database an instance can not be.
fn other_kind() -> String {
    format!("Please provide valid instance type from [{}].", crate::sites::hooks::instances::KINDS.join(", "))
}

/// The digits `Math.random().toString().substring(3)` gives.
fn random_digits() -> String {
    crate::chance::math_random_digits(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_without_words_is_said_in_the_words_of_the_backend() {
        assert_eq!(
            message_of(&Thrown::exception("connect ECONNREFUSED 127.0.0.1:1")),
            "connect ECONNREFUSED 127.0.0.1:1"
        );
        assert_eq!(message_of(&Thrown::exception("")), NOTHING_SAID);
        assert_eq!(message_of(&Thrown::Errors(vec![doc! { "message": "x" }])), NOTHING_SAID);
        assert!(!random_digits().is_empty());
    }

    /// Trying a connection loads the driver of its kind and no other : each kind is tried at an address nobody
    /// listens on (the connection is not made), and the drivers which are loaded are the ones of the kinds tried so
    /// far. A kind of database an instance can not be is not tried : it is said so, and loads nothing.
    #[tokio::test]
    async fn trying_a_connection_loads_the_driver_of_its_kind_only() {
        let (app, _root) = crate::testing::app().await;
        let nobody = "127.0.0.1:1";
        let tried = [
            ("SQLITE_DB", "file:shop.db".to_owned()),
            ("MYSQL_DB", format!("mysql://root:secret@{nobody}/shop")),
            ("MARIA_DB", format!("mariadb://root:secret@{nobody}/shop")),
            ("POSTGRE_SQL_DB", format!("postgresql://postgres:secret@{nobody}/shop")),
            ("MONGO_DB", format!("mongodb://{nobody}/?serverSelectionTimeoutMS=300&directConnection=true")),
        ];
        assert!(app.engines.loaded().is_empty());
        let mut loaded: Vec<&str> = Vec::new();
        for (kind, connection_string) in tried {
            let body = doc! { "instanceType": kind, "connectionString": connection_string };
            let request = ApiRequest { method: "POST".to_owned(), body: Bson::Document(body), ..ApiRequest::default() };
            let output =
                valid(&app, &request, &mut Common::of_account(Arc::new(Document::new()))).await.expect("an answer");
            let Bson::Document(output) = output else { panic!("{kind} : one answer, {output}") };
            if kind == "SQLITE_DB" {
                assert_eq!(output, doc! { "success": false, "data": false, "error": other_kind() }, "{kind}");
            } else {
                assert_eq!(output.get_bool("success").ok(), Some(false), "{kind} : {output}");
                loaded.push(kind);
                loaded.sort_unstable();
            }
            assert_eq!(app.engines.loaded(), loaded, "after {kind}");
        }
        assert_eq!(app.engines.loaded(), app.engines.names());
    }

    /// What trying a connection of `kind` says : the error, for a connection which can not be made.
    async fn error_of_trying(app: &Arc<App>, kind: &str, connection_string: &str) -> String {
        let body = doc! { "instanceType": kind, "connectionString": connection_string };
        let request = ApiRequest { method: "POST".to_owned(), body: Bson::Document(body), ..ApiRequest::default() };
        let output = valid(app, &request, &mut Common::of_account(Arc::new(Document::new()))).await.expect("an answer");
        let Bson::Document(output) = output else { panic!("{kind} : one answer, {output}") };
        assert_eq!(output.get_bool("success").ok(), Some(false), "{kind} : {output}");
        output.get_str("error").expect("an error").to_owned()
    }

    /// Every driver, loaded by the first connection of its kind, goes through its first exchange with a server
    /// ([`crate::engine::test_servers`]), where the test above stops at an address nobody listens on : MySQL and
    /// MariaDB read the error of a greeting, PostgreSQL and MongoDB make the handshake of TLS 1.2 and of TLS 1.3 and
    /// send the first message of their protocol over it. The process stays : rustls built by cranelift killed it at
    /// the end of each handshake of TLS 1.2 (see the workspace `Cargo.toml`).
    #[tokio::test]
    async fn every_driver_goes_through_its_first_exchange_with_a_server() {
        use crate::engine::test_servers::{self, Version};

        let (app, _root) = crate::testing::app().await;
        assert!(app.engines.loaded().is_empty());

        let mysql = test_servers::mysql().await;
        for (kind, scheme) in [("MYSQL_DB", "mysql"), ("MARIA_DB", "mariadb")] {
            let error = error_of_trying(&app, kind, &format!("{scheme}://root:secret@{mysql}/shop")).await;
            assert_eq!(error, "Too many connections", "{kind}");
        }

        for version in [Version::Tls12, Version::Tls13] {
            let (server, spoke) = test_servers::postgresql(version).await;
            let tried = format!("postgresql://postgres:secret@{server}/shop?sslmode=no-verify");
            let error = error_of_trying(&app, "POSTGRE_SQL_DB", &tried).await;
            assert!(spoke.count() >= 1, "PostgreSQL over {version:?} : {error}");

            let (server, spoke) = test_servers::mongodb(version).await;
            let tried = format!(
                "mongodb://{server}/?tls=true&tlsAllowInvalidCertificates=true&directConnection=true&serverSelectionTimeoutMS=500"
            );
            let error = error_of_trying(&app, "MONGO_DB", &tried).await;
            assert!(spoke.count() >= 1, "MongoDB over {version:?} : {error}");
        }

        assert_eq!(app.engines.loaded(), app.engines.names());
    }

    /// A kind of database an instance can not be : it is said in words, and no driver is looked for.
    #[tokio::test]
    async fn a_kind_of_database_an_instance_can_not_be_is_said_so() {
        let (app, _root) = crate::testing::app().await;
        for kind in ["CASSANDRA_DB", "SQLITE_DB"] {
            let error = error_of_trying(&app, kind, "127.0.0.1:1/shop").await;
            assert_eq!(
                error,
                "Please provide valid instance type from [MONGO_DB, MYSQL_DB, MARIA_DB, POSTGRE_SQL_DB]."
            );
        }
        assert!(app.engines.loaded().is_empty());
    }
}
