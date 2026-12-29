//! Statements on what belongs to Supabase itself : its schemas `realtime`, `auth` and `storage`. Supabase's services change them
//! as `supabase_admin` ; the user of a project (`postgres`) may not. On a local database and on a self-hosted one
//! `supabase_admin` has the password of `postgres` : it is asked where the project's own user is refused.

use super::{Context, SqlError};
use crate::engine::postgres::{Failed, Pools, Transaction};

/// The user Supabase's services connect as.
const OWNER: &str = "supabase_admin";
/// `insufficient_privilege` : the user may not do it.
const MAY_NOT: &str = "42501";

/// The connection string of another user of the same server, with the same password. `None` : the text is no URL which names
/// a user, or one of a pooler (`postgres.<project>`), or it is that user already.
fn as_user(url: &str, user: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let ends = rest.find(['/', '?']).unwrap_or(rest.len());
    let (who, host) = rest[..ends].rsplit_once('@')?;
    let (named, password) = who.split_once(':').map_or((who, ""), |(named, password)| (named, password));
    if named.contains('.') || named == user || password.is_empty() {
        return None;
    }
    Some(format!("{scheme}://{user}:{password}@{host}{}", &rest[ends..]))
}

impl Context {
    /// Runs a script on Supabase's own schemas, in one transaction : as the project's user, and where it may not, as their
    /// owner.
    ///
    /// # Errors
    ///
    /// What the server refused the project's user, when the owner can not be asked either.
    pub(super) async fn script_as_owner(&self, script: &str) -> Result<(), SqlError> {
        let refused = match self.sql_script(script).await {
            Err(refused) if refused.code() == Some(MAY_NOT) => refused,
            done => return done,
        };
        let Some(url) = as_user(&self.db_url, OWNER) else { return Err(refused) };
        let named = crate::engine::postgres::database_named_by(&url);
        let Ok(pool) = Pools::default().get(&url, if named.is_some() { "" } else { "postgres" }, 1) else {
            return Err(refused);
        };
        let Ok(mut transaction) = Transaction::open(pool, "BEGIN").await else { return Err(refused) };
        let statements: Vec<String> =
            am_supabase::import::sql::split(script).into_iter().map(|statement| statement.text).collect();
        let steps: Vec<(&str, &[Option<String>])> =
            statements.iter().map(|statement| (statement.as_str(), &[] as &[Option<String>])).collect();
        match transaction.run(&steps, true).await {
            Ok(_) => Ok(()),
            Err(Failed::Statement(_, error)) => Err(SqlError::Server(error)),
            Err(Failed::Other(thrown)) => Err(SqlError::Unreachable(super::said(&thrown))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_owner_is_asked_on_the_same_server_with_the_same_password() {
        let of = |url: &str| as_user(url, OWNER);
        assert_eq!(
            of("postgresql://postgres:p%40ss:1@db.example.com:6432/postgres?sslmode=require").as_deref(),
            Some("postgresql://supabase_admin:p%40ss:1@db.example.com:6432/postgres?sslmode=require")
        );
        assert_eq!(of("postgres://postgres:a@h").as_deref(), Some("postgres://supabase_admin:a@h"));
        for none in [
            "postgresql://postgres@h/postgres",
            "postgresql://h/postgres",
            "host=h user=postgres",
            "postgresql://postgres.abcdef:p@pooler:6543/postgres",
            "postgresql://supabase_admin:p@h/postgres",
        ] {
            assert_eq!(of(none), None, "{none}");
        }
    }
}
