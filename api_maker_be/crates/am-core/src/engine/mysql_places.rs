//! The database a connection of MySQL or MariaDB is in, for the statements somebody wrote ([`super::places`]) : a table they
//! name without its database is looked for there.
//!
//! A connection stays in the database a statement went to (`USE two`), also when its pool resets it (`COM_RESET_CONNECTION`),
//! which takes back everything else a statement left. The server does not say it, so a connection carries where it was left
//! ([`Left`]), as the text of the statement says it, else as the server answers when it is asked.
//!
//! The statements API Maker writes name the database of each table : they run on a connection wherever it is.

use std::any::Any;
use std::sync::Arc;

use mysql_async::prelude::Queryable as _;
use mysql_async::{Conn, Error, Pool, Result};

use super::mysql::ticked;
use super::places::{OfCaller, Place, Places};
use crate::instance::statements::has_word;
use crate::request::Sender;

/// What a server says when it has no database with a name.
const UNKNOWN_DATABASE: u16 = 1049;

/// Where a connection was left. One which carries nothing is at home.
#[derive(Debug)]
struct Left {
    /// The database it is in. `None` : nobody knows, because a statement which can go somewhere did not end, or was one of a
    /// script.
    now: Option<Place>,
    of_caller: OfCaller,
}

impl Left {
    fn of(connection: &Conn) -> Option<&Self> {
        connection.note()?.downcast_ref()
    }

    fn caller_of(connection: &Conn) -> OfCaller {
        Self::of(connection)?.of_caller.clone()
    }

    fn is_at(connection: &Conn, place: &Place) -> bool {
        Self::of(connection).map_or(*place == Place::Home, |left| left.now.as_ref() == Some(place))
    }

    fn note(connection: &mut Conn, now: Option<Place>, of_caller: OfCaller) {
        let is_as_new = now == Some(Place::Home) && of_caller.is_none();
        connection.set_note((!is_as_new).then(|| Arc::new(Self { now, of_caller }) as Arc<dyn Any + Send + Sync>));
    }
}

/// What a text does to the database its connection is in. (A text is one statement : the driver sends no more with one.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Goes {
    /// It leaves the connection where it is. (A procedure which is called can go somewhere : in MariaDB by a text it prepares,
    /// in both when it drops the database. To ask after each call would double the cost of all of them.)
    Not,
    /// It goes to this one (`USE two`).
    To(Arc<str>),
    /// It can go somewhere, and only the server knows where.
    Maybe,
}

impl Goes {
    pub(super) fn of(text: &str) -> Self {
        let (word, rest) = first_word(text);
        let is = |known: &[&str]| known.iter().any(|known| word.eq_ignore_ascii_case(known));
        if is(&["use"]) {
            return name_in(rest).map_or(Self::Maybe, Self::To);
        }
        let can_go = if is(&["drop"]) {
            let (what, _) = first_word(rest);
            ["database", "schema"].iter().any(|known| what.eq_ignore_ascii_case(known))
        } else {
            // A text which runs another one (`EXECUTE IMMEDIATE 'USE two'` of MariaDB), or a block of statements, which MariaDB
            // runs outside of a procedure as well.
            is(&["execute"])
                || is(&["begin", "if", "case", "loop", "while", "repeat", "for", "declare"])
                    && ["execute", "database", "schema"].iter().any(|word| has_word(rest.as_bytes(), word.as_bytes()))
        };
        if can_go { Self::Maybe } else { Self::Not }
    }
}

/// The first word of a text, and what follows it. A comment is no word, what a server runs of one is (`/*!50000 USE two */`).
fn first_word(text: &str) -> (&str, &str) {
    let mut rest = text.trim_start();
    loop {
        let after = if let Some(comment) = rest.strip_prefix("/*") {
            match comment.strip_prefix("M!").or_else(|| comment.strip_prefix('!')) {
                Some(runs) => runs.trim_start_matches(|character: char| character.is_ascii_digit()),
                None => comment.split_once("*/").map_or("", |(_, after)| after),
            }
        } else if rest.starts_with('#')
            || rest.strip_prefix("--").is_some_and(|after| after.starts_with(|character: char| character <= ' '))
        {
            rest.split_once('\n').map_or("", |(_, after)| after)
        } else {
            let end = rest.find(|character: char| !is_of_a_name(character)).unwrap_or(rest.len());
            return rest.split_at(end);
        };
        rest = after.trim_start();
    }
}

fn is_of_a_name(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '$')
}

/// The name of a database, when it is all a text holds.
fn name_in(text: &str) -> Option<Arc<str>> {
    let text = text.trim();
    let text = text.strip_suffix(';').unwrap_or(text).trim_end();
    if let Some(quoted) = text.strip_prefix('`') {
        let name = quoted.strip_suffix('`').filter(|name| !name.is_empty())?;
        return (!name.replace("``", "").contains('`')).then(|| name.replace("``", "`").into());
    }
    (!text.is_empty() && text.chars().all(is_of_a_name)).then(|| text.into())
}

/// A text which runs on a connection.
#[derive(Debug)]
pub(super) struct Going {
    goes: Goes,
    /// What its connection carried before.
    before: Option<Arc<dyn Any + Send + Sync>>,
}

impl Going {
    /// A text is sent next. While one which can go somewhere is on its way, nobody knows where its connection is.
    pub(super) fn begins(connection: &mut Conn, goes: Goes) -> Self {
        if goes == Goes::Not {
            return Self { goes, before: None };
        }
        let before = connection.note().cloned();
        let of_caller = Left::caller_of(connection);
        Left::note(connection, None, of_caller);
        Self { goes, before }
    }
}

/// The databases the statements of one pool run in.
#[derive(Debug)]
pub(super) struct Databases {
    /// The one its connection string names.
    home: Option<Arc<str>>,
    places: Arc<Places>,
}

impl Databases {
    pub(super) fn new(home: Option<&str>, places: Arc<Places>) -> Self {
        Self { home: home.map(Arc::from), places }
    }

    /// A connection which is where a statement of `sender` runs. (Nobody : a statement of API Maker itself.)
    pub(super) async fn connection(&self, pool: &Pool, sender: Option<Sender>) -> Result<Conn> {
        loop {
            let mut connection = pool.get_conn().await?;
            let place = self.places.belongs(Left::of(&connection).and_then(|left| left.of_caller.as_ref()), sender);
            if Left::is_at(&connection, &place) {
                return Ok(connection);
            }
            if let Some(name) = self.name_of(&place) {
                match self.enter(&mut connection, name).await {
                    // It is gone. Until somebody makes it again, who belongs there is in none.
                    Err(Error::Server(error)) if error.code == UNKNOWN_DATABASE => {}
                    entered => return entered.map(|()| connection),
                }
            }
            if Left::is_at(&connection, &Place::Nowhere) {
                return Ok(connection);
            }
            let of_caller = Left::caller_of(&connection);
            let left = connection.leave_database().await;
            let Err(error) = left else {
                Left::note(&mut connection, Some(self.place_of(None)), of_caller);
                return Ok(connection);
            };
            // Nobody uses it again, whatever it is now.
            let _ = connection.disconnect().await;
            if place != Place::Home {
                return Err(error);
            }
            // (The next one is at home, or is new, and begins there.)
            tracing::debug!(%error, "a connection could not be taken out of the database it was left in");
        }
    }

    /// A connection for a script : in the database it is for, or at home when it is for none.
    pub(super) async fn in_database(&self, pool: &Pool, database: &str) -> Result<Conn> {
        if database.is_empty() {
            return self.connection(pool, None).await;
        }
        let mut connection = pool.get_conn().await?;
        self.enter(&mut connection, database.into()).await?;
        Ok(connection)
    }

    async fn enter(&self, connection: &mut Conn, database: Arc<str>) -> Result<()> {
        let sql = format!("USE {}", ticked(&database));
        let going = Going::begins(connection, Goes::To(database));
        let entered = connection.query_drop(sql).await;
        self.ended(connection, going, entered.as_ref().err(), None).await;
        entered
    }

    /// A text of `sender` ended : where its connection is now is noted on it, and is where the next statements of `sender` run.
    pub(super) async fn ended(
        &self,
        connection: &mut Conn,
        Going { goes, before }: Going,
        failed: Option<&Error>,
        sender: Option<Sender>,
    ) {
        // (A connection which was lost is not used again.)
        if goes == Goes::Not || failed.is_some_and(|error| !matches!(error, Error::Server(_))) {
            return;
        }
        let name = match goes {
            Goes::To(name) if failed.is_none() => Some(name),
            // The server took it nowhere.
            Goes::To(_) => return connection.set_note(before),
            // (A block which failed can have gone somewhere before.)
            Goes::Not | Goes::Maybe => match connection.query_first::<Option<String>, _>("SELECT DATABASE()").await {
                Ok(name) => name.flatten().map(Arc::from),
                Err(_) => return,
            },
        };
        let now = self.place_of(name);
        let mut of_caller = Left::caller_of(connection);
        if let Some(sender) = sender {
            // Who is at home and drops that database is at home again once somebody makes it anew.
            let is_home = now == Place::Nowhere && self.places.belongs(of_caller.as_ref(), Some(sender)) == Place::Home;
            self.places.sent(&mut of_caller, sender, if is_home { Place::Home } else { now.clone() });
        }
        Left::note(connection, Some(now), of_caller);
    }

    fn name_of(&self, place: &Place) -> Option<Arc<str>> {
        match place {
            Place::Home => self.home.clone(),
            Place::In(name) => Some(Arc::clone(name)),
            Place::Nowhere => None,
        }
    }

    fn place_of(&self, name: Option<Arc<str>>) -> Place {
        match name {
            name if name == self.home => Place::Home,
            Some(name) => Place::In(name),
            None => Place::Nowhere,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_says_where_it_goes() {
        let to = |name: &str| Goes::To(name.into());
        for (text, goes) in [
            ("USE two", to("two")),
            ("use two;", to("two")),
            (" \n\tUse\n two ; ", to("two")),
            ("USE `two`", to("two")),
            ("USE`two`;", to("two")),
            ("USE `a``b`", to("a`b")),
            ("USE `drop table`", to("drop table")),
            ("USE größe_$1", to("größe_$1")),
            ("-- one\n# two\n/* three */USE two", to("two")),
            // What the server makes of these, it is asked.
            ("USE two -- there", Goes::Maybe),
            ("USE /* there */ two", Goes::Maybe),
            ("USE \"two\"", Goes::Maybe),
            ("USE `a`b`", Goes::Maybe),
            ("USE ``", Goes::Maybe),
            ("USE", Goes::Maybe),
            ("/*!50000 USE two */", Goes::Maybe),
            ("/*! USE two */", Goes::Maybe),
            ("/*M!100100 USE two */", Goes::Maybe),
            ("DROP DATABASE two", Goes::Maybe),
            ("drop /* it */ schema if exists two", Goes::Maybe),
            ("/*!50000 DROP DATABASE two */", Goes::Maybe),
            ("EXECUTE IMMEDIATE 'USE two'", Goes::Maybe),
            ("execute goes", Goes::Maybe),
            ("BEGIN NOT ATOMIC EXECUTE IMMEDIATE 'USE two'; END", Goes::Maybe),
            ("IF 1 = 1 THEN DROP DATABASE two; END IF", Goes::Maybe),
            ("FOR i IN 1..2 DO execute goes; END FOR", Goes::Maybe),
            // These go nowhere, whatever words they hold.
            ("", Goes::Not),
            (";", Goes::Not),
            ("-- USE two", Goes::Not),
            ("/* USE two */", Goes::Not),
            ("/* USE two", Goes::Not),
            ("--USE two", Goes::Not),
            ("SELECT 1", Goes::Not),
            ("SELECT * FROM t USE INDEX (by_name)", Goes::Not),
            ("SELECT 'DROP DATABASE two'", Goes::Not),
            ("INSERT INTO used (name) VALUES ('EXECUTE')", Goes::Not),
            ("users", Goes::Not),
            ("USER two", Goes::Not),
            ("DROP TABLE `database`", Goes::Not),
            ("DROP TABLE t -- DROP DATABASE two", Goes::Not),
            ("CREATE DATABASE two", Goes::Not),
            ("CALL goes()", Goes::Not),
            ("BEGIN", Goes::Not),
            ("BEGIN NOT ATOMIC INSERT INTO databases VALUES (1); DROP TEMPORARY TABLE t; END", Goes::Not),
            ("(SELECT 1)", Goes::Not),
        ] {
            assert_eq!(Goes::of(text), goes, "{text}");
        }
    }

    #[test]
    fn a_name_is_a_place_of_the_pool() {
        let places = || Arc::new(Places::new(std::time::Duration::from_secs(600)));
        let named = Databases::new(Some("home"), places());
        assert_eq!(named.place_of(Some("home".into())), Place::Home);
        assert_eq!(named.place_of(Some("two".into())), Place::In("two".into()));
        assert_eq!(named.place_of(None), Place::Nowhere);
        let unnamed = Databases::new(None, places());
        assert_eq!(unnamed.place_of(None), Place::Home);
        assert_eq!(unnamed.place_of(Some("home".into())), Place::In("home".into()));
    }
}
