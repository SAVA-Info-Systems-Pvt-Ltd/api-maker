//! What was kept of the tables of the project's database (`enableCaching`, and what is read for tokens), dropped when a
//! transaction of the endpoints makes it old.
//!
//! The APIs of API Maker tell what they write ([`crate::instance::written`]). The endpoints write the same tables with
//! statements of their own : `/rest/v1`, `/graphql/v1`, a sign-up whose trigger makes a profile, a file of Storage. The text of
//! a statement and what is known of the database ([`crate::links`]) say what it makes old : the views which show its table,
//! what the triggers and the foreign keys of the table write, what the functions it calls write. That is worked out once for
//! each text. The statements are sent as they are, and what is old is dropped once their transaction is committed, before its
//! answer goes out.
//!
//! Where no text says which tables are written (a mutation of GraphQL, a function which puts its statement together),
//! PostgreSQL says it : it counts the rows a connection writes in each table ([`COUNTS`]). Only such a transaction asks for the
//! counts, before and after its statements, in their round trip.
//!
//! As long as the account of the project keeps nothing, there is nothing to work out.

use std::collections::BTreeMap;
use std::sync::Arc;

use bson::doc;

use super::Context;
use crate::app::{App, collection};
use crate::cache::Change;
use crate::engine::postgres::{Rows, database_named_by};
use crate::error::Outcome;
use crate::instance::written::{self, Counted, Foreseen};
use crate::links;
use crate::request::AmData;

/// The collections [`Watched`] is read from : what was read is read again once one of them changed.
pub(crate) const READ_FROM: [&str; 3] = [collection::USERS, collection::INSTANCES, collection::SECRETS];

/// The database a connection string means which names none.
const DEFAULT_DATABASE: &str = "postgres";

/// The tables somebody made of which this connection wrote rows, with how many it counted. The ones of the transactions it ran a
/// moment ago can still be among them, so this is asked before the statements of a transaction and after them.
///
/// `is_new` : the table was made or changed since the transaction began (a `TRUNCATE` gives it another file). `is_taken` : the
/// rows of the table are not counted, so it is taken as written (one of another server, any one when the server counts nothing).
///
/// Every name is said with its schema : the statement runs with the role and the search path of the caller.
const COUNTS: &str = "SELECT c.oid, n.nspname, c.relname, c.wrote, c.is_new, c.is_taken FROM ( \
      SELECT c.oid, c.relnamespace, c.relname, pg_catalog.pg_stat_get_xact_tuples_inserted(c.oid) \
          + pg_catalog.pg_stat_get_xact_tuples_updated(c.oid) + pg_catalog.pg_stat_get_xact_tuples_deleted(c.oid) AS wrote, \
        pg_catalog.age(c.xmin) <= 0 AS is_new, \
        c.relkind = 'f' OR (SELECT pg_catalog.current_setting('track_counts') <> 'on') AS is_taken \
      FROM pg_catalog.pg_class c \
      WHERE c.relkind IN ('r', 'p', 'm', 'v', 'f') AND c.oid >= 16384 AND c.relpersistence <> 't' OFFSET 0 \
    ) c JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
    WHERE c.wrote > 0 OR c.is_new OR c.is_taken";

/// Where the APIs of the project's account find the project's database : a request to each of its instances which reaches it. (Of
/// the ones on one server one is enough : [`links::Links::together`].)
#[derive(Debug, Default)]
pub(crate) struct Watched {
    places: Vec<AmData>,
    /// Nobody knows : it could not be read, or the server starts and does not know yet whose the project is. What the account
    /// kept before is still there, so a transaction makes all of it old.
    is_unknown: bool,
}

impl Watched {
    /// An instance whose connection string names another address can still reach the project's database (the one of a pooler) :
    /// it counts as one which does, and at worst something of it is dropped for nothing.
    async fn read(app: &App, context: &Context) -> Outcome<Self> {
        #[cfg(test)]
        tests::read(context)?;
        let Some(account) = context.account() else { return Ok(Self { is_unknown: true, ..Self::default() }) };
        let mut watched = Self::default();
        let Some(user) = app.find_one(collection::USERS, doc! { "_id": account }).await? else { return Ok(watched) };
        let asked = database_named_by(&context.db_url).unwrap_or_else(|| DEFAULT_DATABASE.to_owned());
        let of_account = doc! { "user": user.get("_id"), "active": true, "type": "POSTGRE_SQL_DB" };
        let mut met: Vec<(links::Together, String)> = Vec::new();
        for instance in app.find(collection::INSTANCES, of_account).await?.iter() {
            let name = instance.get_str("name").unwrap_or_default();
            let reached = crate::sites::instances::reach(app, &user, Arc::clone(instance), &asked, "").await;
            let Ok((am, _)) = reached else { continue };
            let at = app.links.instance(app, &am);
            let database = at.server.database(&asked).to_owned();
            let is_another = database != asked && at.server.is_at(&context.db_url);
            let is_met = |(together, of): &(links::Together, String)| {
                *of == database && together.iter().any(|(instance, _)| instance == name)
            };
            if is_another || met.iter().any(is_met) {
                continue;
            }
            met.push((app.links.together(app, &am).await, database));
            watched.places.push(am);
        }
        Ok(watched)
    }

    /// Everything the project's account keeps is old, when nobody knows where its tables are.
    async fn tell_of_unknown(&self, app: &App, context: &Context) {
        if !self.is_unknown {
            return;
        }
        let account = match context.account() {
            Some(id) => Some(id),
            None => match app.account_of_path(&context.project.admin_path).await {
                Ok(user) => user.and_then(|user| user.get_object_id("_id").ok()),
                Err(_) => None,
            },
        };
        if let Some(account) = account {
            let everything = format!("AM:temp:user:{}:*", account.to_hex());
            app.answers.drop_kept(&[&everything], Change::Written(None)).await;
        }
    }

    async fn of(app: &App, context: &Context) -> Arc<Self> {
        // While the changes of the other processes can not be heard, what was read may be old ([`App::contexts`]).
        let known = context.kept_answers.get("").filter(|_| app.meta.cache().is_enabled());
        if let Some(watched) = known {
            return watched;
        }
        let generation = context.kept_answers.generation();
        match Self::read(app, context).await {
            Ok(watched) if watched.is_unknown => Arc::new(watched),
            Ok(watched) => {
                let watched = Arc::new(watched);
                context.kept_answers.put(String::new(), Arc::clone(&watched), generation);
                watched
            }
            Err(thrown) => {
                tracing::warn!(error = %super::said(&thrown), "it is not known where the project's database is for its account : what it keeps is dropped");
                Arc::new(Self { is_unknown: true, ..Self::default() })
            }
        }
    }
}

/// Looks at the statements of a transaction before they run (`texts`). `None` where nothing keeps answers (a command of the
/// project's own).
///
/// To be asked before the transaction takes its connection : a connection can be needed here, and when every one waited for
/// another one, none would come back.
pub(super) async fn watch<'a>(context: &'a Context, texts: Vec<&'a str>) -> Option<Watch<'a>> {
    let app = context.realtime.app()?;
    let seen = written::seen(&app);
    let watched = Watched::of(&app, context).await;
    let mut foreseen = Vec::with_capacity(watched.places.len());
    for place in &watched.places {
        foreseen.push(written::foresee(&app, place, &texts).await);
    }
    Some(Watch { context, app, watched, texts, foreseen, seen, is_counting: false, counted: None })
}

/// What the statements of a transaction make old ([`watch`]).
pub(super) struct Watch<'a> {
    context: &'a Context,
    app: Arc<App>,
    watched: Arc<Watched>,
    texts: Vec<&'a str>,
    /// At each place.
    foreseen: Vec<Option<Foreseen>>,
    /// What that follows from ([`written::seen`]).
    seen: (u64, u64),
    is_counting: bool,
    counted: Option<Counted>,
}

impl Watch<'_> {
    /// The statements of a transaction : when nobody can tell which tables they write, the counts are asked before the first one
    /// and after the last one.
    pub(super) fn around(&mut self, statements: &mut Vec<(&str, &[Option<String>])>) {
        self.is_counting = self.foreseen.iter().flatten().any(|foreseen| matches!(foreseen, Foreseen::Counted(_)));
        #[cfg(test)]
        tests::note_transaction(self.context, self.is_counting);
        if self.is_counting {
            statements.insert(0, (COUNTS, &[]));
            statements.push((COUNTS, &[]));
        }
    }

    /// Takes the counts out of what the statements of a transaction gave.
    pub(super) fn count(&mut self, found: &mut Vec<Rows>) {
        if self.is_counting {
            let after = found.pop().unwrap_or_default();
            let before = if found.is_empty() { Rows::default() } else { found.remove(0) };
            self.counted = Some(counted(&before, &after));
        }
    }

    /// The transaction is committed, or nobody knows whether it is : what it made old goes. As anybody's change : whoever asks
    /// for these endpoints does it over HTTP, code of the account too. `wrote` : there were rows to write, as far as the caller
    /// can say.
    pub(super) async fn tell(mut self, wrote: bool) {
        // (Something else can be kept since the statements began, or the tables hang together in another way.)
        if written::seen(&self.app) != self.seen
            && let Some(now) = watch(self.context, std::mem::take(&mut self.texts)).await
        {
            (self.watched, self.foreseen) = (now.watched, now.foreseen);
        }
        self.watched.tell_of_unknown(&self.app, self.context).await;
        for (place, foreseen) in self.watched.places.iter().zip(&self.foreseen) {
            match (foreseen, &self.counted) {
                (None, _) => {}
                (Some(Foreseen::Counted(graph)), Some(counted)) => {
                    written::tell_of_counted(&self.app, place, graph, counted).await;
                }
                (Some(foreseen), _) => written::tell_of_foreseen(&self.app, place, foreseen, wrote).await,
            }
        }
    }
}

/// What was written between two answers of [`COUNTS`].
fn counted(before: &Rows, after: &Rows) -> Counted {
    let was: BTreeMap<&str, &str> = before
        .rows
        .iter()
        .filter_map(|row| match row.as_slice() {
            [Some(table), _, _, Some(wrote), ..] => Some((table.as_str(), wrote.as_str())),
            _ => None,
        })
        .collect();
    let mut counted = Counted::default();
    for row in &after.rows {
        let [Some(table), Some(schema), Some(name), Some(wrote), is_new, is_taken] = row.as_slice() else { continue };
        let named = || (schema.clone(), name.clone());
        if is_new.as_deref() == Some("t") {
            counted.made.insert(named());
        } else if is_taken.as_deref() == Some("t") || was.get(table.as_str()).copied().unwrap_or("0") != wrote {
            counted.written.insert(named());
        }
    }
    counted
}

/// Whether a call of a function of `/rest/v1` can write. pg_graphql says that a query can not (what writes is a mutation), and
/// what it does no text of the database says.
pub(super) fn can_write(schema: &str, function: &str, arguments: &str) -> bool {
    let is_graphql = (schema, function) == (super::graphql::SCHEMA, "graphql");
    // (`\u006dutation` is the word, too.)
    !is_graphql || arguments.contains("mutation") || arguments.contains("\\u")
}

/// Statements changed the tables of the project's database, or the database says that somebody did : how they hang together is
/// read again, and what was kept of them goes.
pub(super) async fn changed(context: &Context) {
    let Some(app) = context.realtime.app() else { return };
    let watched = Watched::of(&app, context).await;
    watched.tell_of_unknown(&app, context).await;
    for place in &watched.places {
        let database = app.links.database(&app, place, place.common.base_param("dbUser"));
        links::changed(&app, place, Some(&database)).await;
    }
}

/// The project starts, or nobody heard for a while what its database says : how the tables hang together is read (again), when
/// something is kept.
pub(super) async fn prepare(context: &Context) {
    let Some(app) = context.realtime.app() else { return };
    let watched = Watched::of(&app, context).await;
    for place in &watched.places {
        written::prepare(&app, place).await;
    }
}

#[cfg(test)]
#[path = "kept_answers_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "kept_answers_races_tests.rs"]
mod races_tests;

#[cfg(test)]
#[path = "kept_answers_deep_tests.rs"]
mod deep_tests;

#[cfg(test)]
#[path = "kept_answers_follow_tests.rs"]
mod follow_tests;
