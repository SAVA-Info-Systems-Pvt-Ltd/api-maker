//! What the functions of a database of PostgreSQL leave on the connection they are called on : a setting
//! ([`super::pg_settings`]), a table of the session, a lock ([`super::pg_things`]). A text which calls one does not say it :
//! `SELECT set_tenant('7')`, where the function does `PERFORM set_config('app.tenant', …, false)`. Whoever got the connection
//! next would read the rows of tenant 7.
//!
//! So the server is asked for the functions which leave anything, and for what calls these ([`read`]) : before the first text of
//! somebody runs, and now and then again beside the texts which follow ([`HOLDS`]). Most databases have none, and a statement
//! costs one look at that. Where there are some, the words of a statement are looked up ([`Names::called_by`]), and what the
//! functions leave is followed as if the statement said it itself.
//!
//! What hangs on such a function leaves the same, and is looked up by its name as well : a view which calls it, a table with a
//! trigger, a policy or a default which does.
//!
//! As long as the server did not say it, a text of somebody counts as one which leaves anything : its connection is taken back
//! as a whole before others get it. (A function somebody changes behind the back of this process is known a while later.)

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use bson::Bson;
use parking_lot::RwLock;

use super::Used;
use super::pg_settings::{self, Sets};
use super::pg_things;
use super::postgres::{Beside, Pool, Rows};
use super::things::{ANYTHING, CONTEXT, CURSORS, Does, LOCKS, OTHERS, STATEMENTS, TABLES};
use crate::error::{Outcome, Thrown};
use crate::instance::statements::has_word;

/// How long it holds what the server said, while texts run.
const HOLDS: Duration = Duration::from_secs(60);
/// How long, when it speaks like PostgreSQL and has no such catalog.
const HOLDS_WITHOUT: Duration = Duration::from_secs(3600);
/// And so many times longer than the server looked for it : however many functions there are, it has no work worth a word with
/// it.
const TIMES_THE_WORK: u32 = 1000;
/// How long the server may look for them while a text waits, and while none does.
const WHILE_ONE_WAITS: Duration = Duration::from_secs(1);
const WHILE_NOBODY_WAITS: Duration = Duration::from_secs(60);
/// How many calls after each other are followed.
const DEEPEST_CALL: usize = 8;
/// How many names are looked for at once.
const NAMES_AT_ONCE: usize = 100;

/// The functions somebody made, each with its language and its text, among the ones whose text says so ([`functions_which`]). (One
/// whose body is no text says it with the statement which made it.)
const FUNCTIONS: &str = "SELECT p.proname::text, l.lanname::text,
        CASE WHEN p.prosrc = '' THEN pg_catalog.pg_get_functiondef(p.oid) ELSE p.prosrc END
    FROM pg_catalog.pg_proc p
    JOIN pg_catalog.pg_language l ON l.oid = p.prolang AND l.lanname NOT IN ('internal', 'c')
    WHERE CASE WHEN p.pronamespace IN (
        SELECT n.oid FROM pg_catalog.pg_namespace n WHERE n.nspname NOT IN ('pg_catalog', 'information_schema')) THEN ";

/// The statement which finds the functions somebody made which are so (`are`). A server has more than 3,000 functions of its own :
/// whose a function is comes first, and only the texts of the others are looked through, in whichever order the server would do
/// that by itself. (On a small server : 1 ms in the place of 300, as long as nobody made any.)
fn functions_which(are: &str) -> String {
    format!("{FUNCTIONS} {are} ELSE false END")
}

/// The body of a function which is no text calls one of the server which leaves something. (To write such a body down, the server
/// waits for whoever changes a table in it : it is asked for the ones which are of interest only.)
const CALLS_ONE_OF_THE_SERVER: &str = "p.prosrc = '' AND pg_catalog.to_jsonb(p) ->> 'prosqlbody' ~ (
        SELECT ':funcid (' || pg_catalog.string_agg(s.oid::text, '|') || ') ' FROM pg_catalog.pg_proc s
        WHERE s.proname ~ '^(set_config|set_limit|pg_(try_)?advisory_(un)?lock)')";

/// What the text of a function has which can leave something. (What it does is read here, from its text.)
const CAN_LEAVE: &str = r#"set_config|set_limit|pg_(try_)?advisory_(un)?lock|\m(temp|temporary|pg_temp|listen|prepare)\M|\mwith\s+hold\M|(^|[;'"`$/])\s*(set|reset|discard)\M|\m(begin|then|else|loop)\s+(set|reset|discard)\M|--[^\n]*\n\s*(set|reset|discard)\M"#;

/// What hangs on something with one of these names, each with that name : views, tables with a trigger, a policy, a default or a
/// check, functions whose body is no text.
const HANGS_ON: &str = "WITH called AS (
        SELECT 'pg_catalog.pg_proc'::pg_catalog.regclass AS class, p.oid, p.proname AS name, p.pronamespace AS schema
        FROM pg_catalog.pg_proc p WHERE pg_catalog.lower(p.proname::text) = ANY ($1::text[])
        UNION ALL
        SELECT 'pg_catalog.pg_class'::pg_catalog.regclass, c.oid, c.relname, c.relnamespace
        FROM pg_catalog.pg_class c WHERE pg_catalog.lower(c.relname::text) = ANY ($1::text[]))
    SELECT DISTINCT COALESCE(c.relname, f.proname)::text, called.name::text
    FROM called
    JOIN pg_catalog.pg_namespace n ON n.oid = called.schema AND n.nspname NOT IN ('pg_catalog', 'information_schema')
    JOIN pg_catalog.pg_depend d ON d.refclassid = called.class AND d.refobjid = called.oid
    LEFT JOIN pg_catalog.pg_proc f ON d.classid = 'pg_catalog.pg_proc'::pg_catalog.regclass AND f.oid = d.objid
    LEFT JOIN pg_catalog.pg_rewrite r ON d.classid = 'pg_catalog.pg_rewrite'::pg_catalog.regclass AND r.oid = d.objid
    LEFT JOIN pg_catalog.pg_trigger t ON d.classid = 'pg_catalog.pg_trigger'::pg_catalog.regclass AND t.oid = d.objid
    LEFT JOIN pg_catalog.pg_policy o ON d.classid = 'pg_catalog.pg_policy'::pg_catalog.regclass AND o.oid = d.objid
    LEFT JOIN pg_catalog.pg_attrdef a ON d.classid = 'pg_catalog.pg_attrdef'::pg_catalog.regclass AND a.oid = d.objid
    LEFT JOIN pg_catalog.pg_constraint k ON d.classid = 'pg_catalog.pg_constraint'::pg_catalog.regclass AND k.oid = d.objid
    LEFT JOIN pg_catalog.pg_class c ON c.oid = COALESCE(r.ev_class, t.tgrelid, o.polrelid, a.adrelid, k.conrelid)
    WHERE COALESCE(c.relname, f.proname) <> called.name";

/// What a statement leaves on its connection : by its own words, and by what it calls.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Leaves {
    /// The names of the settings it can change. `None` : it changes none.
    pub(super) sets: Option<BTreeSet<String>>,
    /// What else it makes there.
    pub(super) does: Option<Does>,
    /// The kinds of things which what it calls needs, and which were left before it. (Its own words say what else it needs.)
    pub(super) needs: u8,
    /// What the functions leave can be something else after it.
    pub(super) changes_functions: bool,
}

impl Leaves {
    /// What a text of somebody leaves : anything, as long as the functions are not known. `values` : the ones of its parameters.
    pub(super) fn of_a_text(functions: &Functions, text: &str, values: &[Bson]) -> Self {
        let mut leaves = Self::of(pg_settings::named_in(text, values), pg_things::done_by(text), 0);
        if let Some(called) = functions.called_by_somebody(text) {
            leaves.add(&called);
        }
        leaves.changes_functions = can_change(text, &leaves);
        leaves
    }

    /// What the body of a function leaves by its words.
    fn of_a_body(language: &str, body: &str) -> Self {
        if !matches!(language, "sql" | "plpgsql") {
            return Self::some(kinds_of(body));
        }
        let (does, needs) = pg_things::done_by_a_body(body);
        // (What else a function needs it has made itself.)
        Self::of(pg_settings::named_in_a_body(body), does, needs & LOCKS)
    }

    fn of(sets: Option<Sets>, does: Option<Does>, needs: u8) -> Self {
        let mut leaves = Self { sets: None, does, needs, changes_functions: false };
        if let Some(Sets { names, has_unknown }) = sets {
            leaves.sets = Some(names);
            // (Nobody can ask for a setting without its name, nor give it to another connection.)
            if has_unknown {
                leaves.does.get_or_insert_default().add(&Does::some(CONTEXT));
            }
        }
        leaves
    }

    /// Things of these kinds, and more is not known of them.
    pub(super) fn some(kinds: u8) -> Self {
        Self { does: (kinds != 0).then(|| Does::some(kinds)), ..Self::default() }
    }

    fn is_nothing(&self) -> bool {
        self.sets.is_none() && self.does.is_none() && self.needs == 0
    }

    pub(super) fn add(&mut self, others: &Self) {
        if let Some(names) = &others.sets {
            self.sets.get_or_insert_default().extend(names.iter().cloned());
        }
        if let Some(does) = &others.does {
            self.does.get_or_insert_default().add(does);
        }
        self.needs |= others.needs;
        self.changes_functions |= others.changes_functions;
    }
}

/// The kinds of things a body can leave which is neither SQL nor PL/pgSQL, by the texts between its quotes :
/// `plpy.execute("SET ROLE two")`.
fn kinds_of(body: &str) -> u8 {
    let is = |word: &str, known: &[&str]| known.iter().any(|known| word.eq_ignore_ascii_case(known));
    let mut kinds = 0;
    for (quotes, part) in body.split(['"', '\'', '`']).enumerate() {
        let part = part.trim_start();
        let words = part.split(|sign: char| !sign.is_alphanumeric() && sign != '_').filter(|word| !word.is_empty());
        let words: Vec<&str> = words.collect();
        for (at, word) in words.iter().enumerate() {
            // (The word `"set"` alone is no statement.)
            let begins = at == 0 && quotes > 0 && part.starts_with(word) && part.len() > word.len();
            let follows = |known: &[&str]| at > 0 && is(words[at - 1], known);
            let is_local = || words.get(at + 1).is_some_and(|next| is(next, &["local"]));
            kinds |= if begins && is(word, &["set", "reset", "discard"]) && !is_local() || is(word, &["set_config"]) {
                CONTEXT
            } else if is(word, &["pg_temp"])
                || is(word, &["temp", "temporary"]) && follows(&["create", "replace", "into", "local", "global"])
            {
                TABLES
            } else if is(word, &["pg_advisory_lock", "pg_advisory_lock_shared"])
                || is(word, &["pg_try_advisory_lock", "pg_try_advisory_lock_shared"])
            {
                LOCKS
            } else if begins && is(word, &["prepare"]) {
                STATEMENTS
            } else if begins && is(word, &["listen"]) {
                OTHERS
            } else if is(word, &["hold"]) && follows(&["with"]) {
                CURSORS
            } else {
                0
            };
        }
    }
    kinds
}

/// Whether a text can change what the functions leave. `leaves` : what it does by its words, and by what it names. (The body of a
/// function is a part of the text which makes it. One which leaves nothing any more is known a while later.)
fn can_change(text: &str, leaves: &Leaves) -> bool {
    let has = |words: &[&str]| words.iter().any(|word| has_word(text.as_bytes(), word.as_bytes()));
    if !has(&["create", "alter"]) {
        return false;
    }
    let hangs_on_one = ["function", "procedure", "routine", "trigger", "view", "policy", "default"];
    has(&["extension"]) || !leaves.is_nothing() && has(&hangs_on_one)
}

/// What leaves something, by its name in small letters : a function, or what hangs on one.
#[derive(Debug, Default)]
struct Names {
    leaves: crate::FastMap<String, Leaves>,
    /// The names among them which are no word.
    with_signs: Vec<String>,
}

impl Names {
    /// Gives whether that was not known yet.
    fn add(&mut self, name: &str, leaves: &Leaves) -> bool {
        if let Some(known) = self.leaves.get_mut(name) {
            let before = known.clone();
            known.add(leaves);
            return *known != before;
        }
        if !name.bytes().all(is_letter) {
            self.with_signs.push(name.to_owned());
        }
        self.leaves.insert(name.to_owned(), leaves.clone());
        true
    }

    /// What a text leaves by what it names. (Wherever it does : a column with the name of such a function costs a question.)
    fn called_by(&self, text: &str) -> Option<Leaves> {
        if self.leaves.is_empty() {
            return None;
        }
        let mut found: Option<Leaves> = None;
        let mut add = |leaves: &Leaves| found.get_or_insert_default().add(leaves);
        for word in text.as_bytes().split(|byte| !is_letter(*byte)).filter(|word| !word.is_empty()) {
            if let Some(leaves) = in_small_letters(word, |name| self.leaves.get(name)) {
                add(leaves);
            }
        }
        if !self.with_signs.is_empty() {
            let text = text.to_lowercase();
            let named = self.with_signs.iter().filter(|name| text.contains(*name));
            named.filter_map(|name| self.leaves.get(name)).for_each(add);
        }
        found
    }
}

/// Whether a byte is a part of a name which stands without quotes.
fn is_letter(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$') || !byte.is_ascii()
}

/// Looks something up by a word in small letters.
fn in_small_letters<T>(word: &[u8], look: impl FnOnce(&str) -> Option<T>) -> Option<T> {
    /// (PostgreSQL has no longer name.)
    const LONGEST: usize = 63;
    let mut small = [0; LONGEST];
    let small = small.get_mut(..word.len())?;
    small.copy_from_slice(word);
    small.make_ascii_lowercase();
    let small = std::str::from_utf8(small).ok()?;
    if small.is_ascii() { look(small) } else { look(&small.to_lowercase()) }
}

/// What the server said of its functions.
#[derive(Debug, Default)]
enum Said {
    /// It was not asked.
    #[default]
    Nothing,
    /// It looks for longer than a statement waits.
    NotYet,
    /// The ones which leave something, and what calls them.
    These(Names),
}

/// When it is asked again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asks {
    /// Before the next text of somebody runs.
    First,
    /// While the statements go on.
    Beside,
    NotNow,
}

/// What is known of the functions of a database.
#[derive(Debug)]
struct Known {
    said: Said,
    /// Since when it is known, and how long it holds.
    since: Used,
    holds: Duration,
    /// How often functions were changed, and how often they had been when the server was asked for what it said.
    changes: u64,
    asked_after: u64,
    /// Somebody asks the server beside the statements ([`AsksNow`]) : the ones which come meanwhile leave it at that. (Hundreds
    /// come before a server answered for the first time. If each of them asked, it would look for the same for minutes.)
    is_asked: bool,
}

impl Default for Known {
    fn default() -> Self {
        let (said, since) = (Said::Nothing, Used::now_used());
        Self { said, since, holds: Duration::ZERO, changes: 0, asked_after: 0, is_asked: false }
    }
}

impl Known {
    fn asks(&self) -> Asks {
        match self.said {
            Said::Nothing => Asks::First,
            Said::These(_) if self.changes != self.asked_after => Asks::First,
            _ if self.since.unused_for(self.holds) => Asks::Beside,
            _ => Asks::NotNow,
        }
    }

    /// Whether the server is to be asked again, and nobody does yet.
    fn wants_somebody(&self) -> bool {
        !self.is_asked && self.asks() != Asks::NotNow
    }

    fn called_by(&self, text: &str) -> Option<Leaves> {
        match &self.said {
            Said::Nothing => None,
            Said::NotYet => Some(Leaves::some(ANYTHING)),
            Said::These(names) => names.called_by(text),
        }
    }
}

/// The functions of the database of a pool which leave something.
#[derive(Debug, Default)]
pub(super) struct Functions {
    known: RwLock<Known>,
    /// One asks the server at a time.
    asked: tokio::sync::Mutex<()>,
}

impl Functions {
    /// What a statement of API Maker leaves by what it calls, as far as that is known, and whether the server is to be asked
    /// again.
    pub(super) fn called_by(&self, text: &str) -> (Option<Leaves>, bool) {
        let known = self.known.read();
        (known.called_by(text), known.wants_somebody())
    }

    /// What a text of somebody leaves by what it calls.
    fn called_by_somebody(&self, text: &str) -> Option<Leaves> {
        let known = self.known.read();
        let mut called = known.called_by(text);
        if known.asks() == Asks::First {
            called.get_or_insert_default().add(&Leaves::some(ANYTHING));
        }
        called
    }

    /// Functions were changed : what is known of them can be old.
    pub(super) fn are_changed(&self) {
        self.known.write().changes += 1;
    }

    fn changes(&self) -> u64 {
        self.known.read().changes
    }

    /// The server said it, which was asked once so many changes were made.
    fn are(&self, said: Said, holds: Duration, asked_after: u64) {
        let mut known = self.known.write();
        let (changes, is_asked) = (known.changes, known.is_asked);
        *known = Known { said, since: Used::now_used(), holds, changes, asked_after, is_asked };
    }

    fn asks(&self) -> Asks {
        self.known.read().asks()
    }

    /// Whether the server is to be asked beside the statements : by the first one which asks this, until it is done with it
    /// ([`Functions::are_asked`]).
    fn are_old(&self) -> bool {
        let mut known = self.known.write();
        let are_old = known.wants_somebody();
        if are_old {
            known.is_asked = true;
            known.since.now();
            known.holds = known.holds.max(HOLDS);
        }
        are_old
    }

    /// Whoever asked the server beside the statements is done with it.
    fn are_asked(&self) {
        self.known.write().is_asked = false;
    }
}

/// Somebody asks the server beside the statements, as long as this is there.
struct AsksNow(Arc<Pool>);

impl Drop for AsksNow {
    fn drop(&mut self) {
        self.0.functions().are_asked();
    }
}

/// Why the server did not say which functions leave something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    /// It is not reached.
    IsNotThere,
    /// It takes nobody at the moment, or not this one.
    TakesNobody,
    /// It looked for too long.
    IsTooSlow,
    /// It speaks like PostgreSQL, and has no such catalog.
    HasNone,
}

impl Why {
    fn of(thrown: &Thrown) -> Self {
        const TOOK_TOO_LONG: &str = "57014";
        const NOBODY: [&str; 5] = ["08", "28", "3D", "53", "57P"];
        let Thrown::Exception(exception) = thrown else { return Self::IsNotThere };
        // (An error of the server has both. The one of a socket has a code as well : `ECONNREFUSED`.)
        let (Ok(_), Ok(code)) = (exception.fields.get_str("severity"), exception.fields.get_str("code")) else {
            return Self::IsNotThere;
        };
        if code == TOOK_TOO_LONG {
            Self::IsTooSlow
        } else if NOBODY.iter().any(|kind| code.starts_with(kind)) {
            Self::TakesNobody
        } else {
            Self::HasNone
        }
    }
}

/// What a text of somebody leaves on its connection, by its words and by what it calls. `is_inside` : it runs in a transaction
/// they opened before.
///
/// # Errors
///
/// The server is not reached : the text would not reach it either.
pub(super) async fn left_by(pool: &Arc<Pool>, text: &str, values: &[Bson], is_inside: bool) -> Outcome<Leaves> {
    // (What the server is asked can wait for a lock of that transaction.)
    if !is_inside {
        are_known(pool).await?;
    }
    Ok(Leaves::of_a_text(pool.functions(), text, values))
}

/// Makes sure that the functions are known, before a statement runs which can call any : the first time, it waits for the server.
///
/// # Errors
///
/// The server is not reached.
pub(super) async fn are_known(pool: &Arc<Pool>) -> Outcome<()> {
    match pool.functions().asks() {
        Asks::NotNow => {}
        Asks::Beside => asks_beside(pool),
        Asks::First => Box::pin(asks(pool)).await?,
    }
    Ok(())
}

/// Asks the server while a statement waits.
async fn asks(pool: &Arc<Pool>) -> Outcome<()> {
    let functions = pool.functions();
    // (Somebody else can ask it already, for longer than this one waits.)
    let Ok(_one) = tokio::time::timeout(WHILE_ONE_WAITS, functions.asked.lock()).await else { return Ok(()) };
    if functions.asks() != Asks::First {
        return Ok(());
    }
    let changes = functions.changes();
    let thrown = match read(pool, WHILE_ONE_WAITS).await {
        Ok((names, holds)) => {
            functions.are(Said::These(names), holds, changes);
            return Ok(());
        }
        Err(thrown) => thrown,
    };
    match Why::of(&thrown) {
        Why::IsNotThere => return Err(thrown),
        // (The statement is told so itself.)
        Why::TakesNobody => {}
        Why::HasNone => functions.are(Said::These(Names::default()), HOLDS_WITHOUT, changes),
        Why::IsTooSlow => {
            functions.are(Said::NotYet, Duration::ZERO, changes);
            asks_while_they_go_on(pool, WHILE_NOBODY_WAITS);
        }
    }
    Ok(())
}

/// Asks the server while the statements go on, when what is known is old. (It holds until the server answers.)
pub(super) fn asks_beside(pool: &Arc<Pool>) {
    asks_while_they_go_on(pool, WHILE_ONE_WAITS);
}

/// `at_first` : how long it may look. When that was not enough, it is asked once more, for as long as it may.
fn asks_while_they_go_on(pool: &Arc<Pool>, at_first: Duration) {
    if !pool.functions().are_old() {
        return;
    }
    let now = AsksNow(Arc::clone(pool));
    tokio::spawn(async move {
        let pool = &now.0;
        let functions = pool.functions();
        let _one = functions.asked.lock().await;
        let changes = functions.changes();
        let mut asked = read(pool, at_first).await;
        if at_first < WHILE_NOBODY_WAITS && asked.as_ref().is_err_and(|thrown| Why::of(thrown) == Why::IsTooSlow) {
            asked = read(pool, WHILE_NOBODY_WAITS).await;
        }
        let thrown = match asked {
            Ok((names, holds)) => return functions.are(Said::These(names), holds, changes),
            Err(thrown) => thrown,
        };
        tracing::debug!(?thrown, "the functions of a database of PostgreSQL could not be read");
        let is_known = matches!(functions.known.read().said, Said::These(_));
        match Why::of(&thrown) {
            // (What was known before is better than nothing.)
            _ if is_known => {}
            Why::HasNone => functions.are(Said::These(Names::default()), HOLDS_WITHOUT, changes),
            Why::IsTooSlow => {
                tracing::warn!(
                    "PostgreSQL could not say within a minute which functions of a database change the session of their \
                     caller : what they leave there is not taken back for the next one"
                );
                functions.are(Said::These(Names::default()), WHILE_NOBODY_WAITS * TIMES_THE_WORK, changes);
            }
            Why::IsNotThere | Why::TakesNobody => functions.are(Said::Nothing, HOLDS, changes),
        }
    });
}

/// Asks the server for the functions which leave something, and for what calls them : other functions, views, tables. `at_most` :
/// how long it may look through the functions. Gives how long that holds as well.
async fn read(pool: &Arc<Pool>, at_most: Duration) -> Outcome<(Names, Duration)> {
    let mut server = Beside::of(pool, at_most <= WHILE_ONE_WAITS).await?;
    let mut took = Duration::ZERO;
    let mut found_which = async |server: &mut Beside, are: &str| {
        let left = at_most.saturating_sub(took).as_millis().max(1);
        let text = format!("SET LOCAL statement_timeout = {left}; {}", functions_which(are));
        let (found, time) = server.run(&text, &[]).await?;
        took += time;
        Outcome::Ok(texts_of(found))
    };
    let mut found = Names::default();
    let can_leave = format!("p.prosrc ~* $am${CAN_LEAVE}$am$ OR {CALLS_ONE_OF_THE_SERVER}");
    for [name, language, body] in found_which(&mut server, &can_leave).await? {
        let leaves = Leaves::of_a_body(&language, &body);
        if !leaves.is_nothing() {
            found.add(&name.to_lowercase(), &leaves);
        }
    }
    // What calls them, with the text which says so : the body of a function, or the name of what a view or a table hangs on.
    let mut calls: Vec<(String, String)> = Vec::new();
    let mut names: BTreeSet<String> = found.leaves.keys().cloned().collect();
    let mut new: Vec<String> = names.iter().cloned().collect();
    for _ in 0..DEEPEST_CALL {
        let known = calls.len();
        for some in new.chunks(NAMES_AT_ONCE) {
            let have_one = format!("p.prosrc ~* $am${}$am$", names_in(some));
            let callers = found_which(&mut server, &have_one).await?;
            calls.extend(callers.map(|[name, _, body]| (name.to_lowercase(), body)));
            let listed = am_supabase::ident::array_literal(some.iter().map(|name| Some(name.as_str())));
            let (hang_on_one, _) = server.run(HANGS_ON, &[Some(listed)]).await?;
            calls.extend(texts_of(hang_on_one).map(|[name, called]| (name.to_lowercase(), called)));
        }
        new = calls[known..]
            .iter()
            .filter(|(name, _)| names.insert(name.clone()))
            .map(|(name, _)| name.clone())
            .collect();
        if new.is_empty() {
            break;
        }
    }
    for _ in 0..DEEPEST_CALL {
        let mut is_more = false;
        for (name, text) in &calls {
            if let Some(leaves) = found.called_by(text) {
                is_more |= found.add(name, &leaves);
            }
        }
        if !is_more {
            break;
        }
    }
    Ok((found, HOLDS.max(took.saturating_mul(TIMES_THE_WORK))))
}

/// The rows of an answer, each of so many texts.
fn texts_of<const MANY: usize>(rows: Rows) -> impl Iterator<Item = [String; MANY]> {
    rows.rows.into_iter().filter_map(|row| row.into_iter().collect::<Option<Vec<String>>>()?.try_into().ok())
}

/// What a text matches which has one of these names.
fn names_in(names: &[String]) -> String {
    let named = names.iter().map(|name| {
        let is_word = name.bytes().all(|byte| is_letter(byte) && byte != b'$');
        if is_word {
            return format!(r"\m{name}\M");
        }
        let is_sign = |letter: char| letter.is_ascii() && !letter.is_ascii_alphanumeric() && letter != '_';
        name.chars().fold(String::new(), |mut said, letter| {
            said.extend(is_sign(letter).then_some('\\').into_iter().chain([letter]));
            said
        })
    });
    named.collect::<Vec<String>>().join("|")
}

#[cfg(test)]
mod tests {
    use super::super::tests_let_pass;
    use super::*;
    use crate::error::Exception;

    fn sets(names: &[&str]) -> Leaves {
        let names = names.iter().map(|name| (*name).to_owned()).collect();
        Leaves { sets: Some(names), ..Leaves::default() }
    }

    fn known_of(names: &[(&str, &Leaves)]) -> Names {
        let mut known = Names::default();
        for (name, leaves) in names {
            known.add(name, leaves);
        }
        known
    }

    #[test]
    fn the_body_of_a_function_says_what_it_leaves() {
        let of = |language: &str, body: &str| Leaves::of_a_body(language, body);
        let body = "BEGIN PERFORM set_config('app.tenant', $1, false); END";
        assert_eq!(of("plpgsql", body), sets(&["app.tenant"]));
        for body in [
            "BEGIN PERFORM set_config('app.tenant', $1, true); END",
            "BEGIN SET LOCAL app.tenant = '7'; END",
            "DECLARE temp int; BEGIN temp := 1; RETURN temp; END",
            "UPDATE here SET name = 'reset'",
        ] {
            assert!(of("plpgsql", body).is_nothing(), "{body}");
        }
        // Whatever name it is told.
        let leaves = of("plpgsql", "BEGIN PERFORM set_config(name, value, false); END");
        assert_eq!(leaves.does.expect("it can leave anything of its session").leaves.kinds, CONTEXT);
        for (body, kinds) in [
            ("BEGIN CREATE TEMP TABLE IF NOT EXISTS one (n int); END", TABLES),
            // (Nobody can say from here whether it gets that far.)
            ("BEGIN CREATE TEMP TABLE one (n int); IF $1 THEN DROP TABLE one; END IF; END", TABLES),
            ("SELECT pg_advisory_lock(1)", LOCKS),
            ("BEGIN LISTEN here; END", OTHERS),
        ] {
            assert_eq!(of("plpgsql", body).does.map(|does| does.leaves.kinds), Some(kinds), "{body}");
        }
        assert_eq!(of("sql", "SELECT pg_advisory_unlock(1)").needs, LOCKS);
    }

    #[test]
    fn a_body_in_another_language_says_it_between_its_quotes() {
        for (body, kinds) in [
            ("plpy.execute(\"SET ROLE two\")", CONTEXT),
            ("plpy.execute('set app.tenant = 7')", CONTEXT),
            ("spi_exec_query(\"RESET ALL\")", CONTEXT),
            ("plpy.execute(\"SELECT set_config('app.tenant', '7', false)\")", CONTEXT),
            ("plpy.execute(\"CREATE TEMP TABLE one (n int)\")", TABLES),
            ("plpy.execute('''\n  create or replace temporary view one as select 1''')", TABLES),
            ("plv8.execute(`SELECT pg_advisory_lock(1)`)", LOCKS),
            ("plpy.execute(\"PREPARE one AS SELECT 1\")", STATEMENTS),
            ("plpy.execute(\"LISTEN here\")", OTHERS),
            ("plpy.execute(\"DECLARE one CURSOR WITH HOLD FOR SELECT 1\")", CURSORS),
            ("plpy.execute(\"SET ROLE two\"); plpy.execute(\"LISTEN here\")", CONTEXT | OTHERS),
            ("plpy.execute(\"SET LOCAL app.tenant = 7\")", 0),
            ("one = {\"set\": 1, \"temp\": 2}; one[\"set\"] = set([1]); listen = 'hold'", 0),
            ("plpy.execute(\"UPDATE here SET name = 'two'\"); temp = 4; prepare = plpy.prepare", 0),
            ("", 0),
        ] {
            assert_eq!(kinds_of(body), kinds, "{body}");
        }
    }

    #[test]
    fn a_text_which_changes_what_functions_leave_is_told_from_the_others() {
        let functions = Functions::default();
        functions.are(Said::These(known_of(&[("sets_it", &sets(&["app.tenant"]))])), HOLDS, 0);
        for (text, is_so) in [
            ("CREATE FUNCTION one() RETURNS text LANGUAGE sql AS $$ SELECT set_config('a.b', '1', false) $$", true),
            ("create or replace procedure one() language sql as $$ select sets_it() $$", true),
            ("ALTER FUNCTION sets_it() RENAME TO other", true),
            ("CREATE TRIGGER one BEFORE INSERT ON here FOR EACH ROW EXECUTE FUNCTION sets_it()", true),
            ("CREATE VIEW one AS SELECT sets_it()", true),
            ("ALTER TABLE here ALTER COLUMN name SET DEFAULT sets_it()", true),
            ("CREATE EXTENSION one", true),
            ("CREATE FUNCTION one() RETURNS int LANGUAGE sql AS $$ SELECT 1 $$", false),
            ("CREATE TABLE one (name text)", false),
            ("SELECT sets_it()", false),
            ("SELECT 'create function'", false),
        ] {
            assert_eq!(Leaves::of_a_text(&functions, text, &[]).changes_functions, is_so, "{text}");
        }
    }

    #[test]
    fn a_function_is_found_however_its_name_is_written() {
        let (one, two) = (sets(&["a.one"]), sets(&["a.two"]));
        let known = known_of(&[("set_one", &one), ("prix_né", &one), ("sets it $1 (of it)", &two), ("a$b", &two)]);
        for (text, leaves) in [
            ("SELECT set_one()", Some(&one)),
            ("select public.SET_ONE ( 1 )", Some(&one)),
            ("SELECT \"public\".\"set_one\"()", Some(&one)),
            ("SELECT PRIX_NÉ()", Some(&one)),
            ("SELECT prix_né()", Some(&one)),
            ("SELECT \"Sets it $1 (of it)\"()", Some(&two)),
            ("SELECT a$b()", Some(&two)),
            ("SELECT set_one_more(), one_set_one()", None),
            ("SELECT sets it (of it)", None),
            ("", None),
            (&"x".repeat(200), None),
        ] {
            assert_eq!(known.called_by(text).as_ref(), leaves, "{text}");
        }
        let both = known.called_by("SELECT set_one(), a$b()").expect("both");
        assert_eq!(both, sets(&["a.one", "a.two"]));
        assert_eq!(Names::default().called_by("SELECT set_one()"), None);
        // One name can be the one of several functions.
        let mut known = known;
        assert!(known.add("set_one", &two) && !known.add("set_one", &two));
        assert_eq!(known.called_by("SELECT set_one()"), Some(both));
    }

    #[test]
    fn the_server_is_asked_for_names_as_they_are() {
        let names = ["set_one", "a$b", "of whom (it is) $1", "prix_né", "it's \\ [here]"].map(str::to_owned);
        let asked = r"\mset_one\M|a\$b|of\ whom\ \(it\ is\)\ \$1|\mprix_né\M|it\'s\ \\\ \[here\]";
        assert_eq!(names_in(&names), asked);
    }

    /// Before the server said anything, statements of API Maker are as they always were, and a text of somebody can leave
    /// anything.
    #[test]
    fn what_is_known_of_the_functions_gets_old() {
        const TEXT: &str = "SELECT sets_it()";
        let leaves = sets(&["app.tenant"]);
        let known = || Said::These(known_of(&[("sets_it", &leaves)]));
        let is_anything =
            |found: Option<Leaves>| found.and_then(|it| it.does).is_some_and(|it| it.leaves.kinds == ANYTHING);
        let functions = Functions::default();
        assert_eq!(functions.asks(), Asks::First);
        assert_eq!(functions.called_by(TEXT), (None, true));
        assert!(is_anything(functions.called_by_somebody("SELECT 1")));
        assert!(functions.are_old() && !functions.are_old(), "one asks for it");
        assert_eq!(
            functions.called_by(TEXT),
            (None, false),
            "the ones which come before the server answers leave it at that"
        );
        assert_eq!(functions.asks(), Asks::First, "a text of somebody waits for the answer all the same");
        functions.are_asked();
        assert!(functions.are_old(), "it did not answer : the next one asks");
        functions.are_asked();

        functions.are(Said::NotYet, Duration::ZERO, 0);
        assert!(is_anything(functions.called_by(TEXT).0) && is_anything(functions.called_by_somebody(TEXT)));
        assert!(functions.are_old() && !functions.are_old(), "one asks for it");
        assert_eq!(functions.asks(), Asks::NotNow);
        functions.are_changed();
        assert_eq!(functions.asks(), Asks::NotNow, "whoever looks for them already goes on");
        assert!(!functions.called_by(TEXT).1);
        functions.are_asked();

        // Something was changed since that one began.
        functions.are(known(), HOLDS, 0);
        assert_eq!(functions.asks(), Asks::First);
        assert_eq!(functions.called_by(TEXT), (Some(leaves.clone()), true), "it goes by what was known");
        assert!(is_anything(functions.called_by_somebody(TEXT)));

        functions.are(known(), HOLDS, 1);
        assert_eq!(functions.asks(), Asks::NotNow);
        assert_eq!(functions.called_by(TEXT), (Some(leaves.clone()), false));
        assert_eq!(functions.called_by_somebody(TEXT), Some(leaves.clone()));
        assert_eq!(functions.called_by_somebody("SELECT 1"), None);
        tests_let_pass(HOLDS.as_secs() - 1);
        assert_eq!(functions.asks(), Asks::NotNow);
        tests_let_pass(1);
        assert_eq!(functions.asks(), Asks::Beside);
        assert_eq!(functions.called_by_somebody(TEXT), Some(leaves.clone()), "nobody waits");
        assert!(functions.are_old() && !functions.are_old(), "one asks for it");
        assert_eq!(functions.called_by(TEXT), (Some(leaves.clone()), false));

        // Functions change while thousands of statements run : one of them asks, whatever the others know.
        functions.are_changed();
        functions.are(known(), HOLDS, 1);
        assert_eq!(functions.asks(), Asks::First);
        assert!(!functions.called_by(TEXT).1 && !functions.are_old(), "somebody asks already");
        functions.are_asked();
        assert!(functions.called_by(TEXT).1 && functions.are_old());
    }

    #[test]
    fn a_server_can_have_many_reasons_to_say_nothing() {
        let of = |code: &str, is_of_the_server: bool| {
            let mut exception = Exception::new("no");
            exception.fields.insert("code", code);
            if is_of_the_server {
                exception.fields.insert("severity", "ERROR");
            }
            Why::of(&Thrown::from(exception))
        };
        assert_eq!(of("ECONNREFUSED", false), Why::IsNotThere);
        assert_eq!(Why::of(&Thrown::exception("Connection terminated unexpectedly")), Why::IsNotThere);
        assert_eq!(of("57014", true), Why::IsTooSlow);
        for code in ["53300", "57P03", "28P01", "3D000", "08P01"] {
            assert_eq!(of(code, true), Why::TakesNobody, "{code}");
        }
        for code in ["42P01", "42883", "42501", "0A000", "XX000"] {
            assert_eq!(of(code, true), Why::HasNone, "{code}");
        }
    }
}
