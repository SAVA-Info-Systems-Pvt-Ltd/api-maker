//! The sessions of the people of the admin panel (`am_user_sessions`) : one for every sign in, named by the tokens it
//! gives (the claim [`CLAIM`]). The page Active Sessions lists them, and a person ends one there : its tokens are refused
//! from then on, on every server, long before they run out.
//!
//! - A sign in starts one ([`start`]) : where it came from (address, browser, system, device), how the person proved who
//!   they are (password, authenticator, recovery code), and whether that device or that address is new for the person.
//! - The refresh token renews it ([`renew`]) : it lasts as long as its tokens do (`validUntil`), and no longer.
//! - Every request of the panel checks that it stands ([`stands`]), from the cache of the store. The cache of the
//!   collection is dropped on every server when a session ends ([`crate::sites::written`]), and only then : a renewal or
//!   a request which is noted ([`seen`]) leave it as it is.
//! - A token made before sessions were kept names none. It stands as before, unless its person ended every session after
//!   it was signed (a cut-off, [`CUTOFF`]) ; its refresh token is given a session of its own ([`adopt`]).
//! - The store removes a session [`KEPT_DAYS`] days after it ended or ran out (`expireAt`).
//!
//! Whose sessions a person sees and ends ([`Scope`]) : the root user every one, an admin its own and the ones of the
//! developers of its account, a developer its own.
//!
//! A session is active while a tab of the panel is open with it : the tab keeps a web socket to a server, with a token
//! of the session. Every server says how many of those sockets it holds ([`tabs_here`]). A session which stands but has
//! no tab open is idle : it is listed with the inactive ones, and it can still be signed out (its tokens still work).

use std::time::{Duration, Instant};

use bson::oid::ObjectId;
use bson::{Bson, DateTime, Document, doc};
use parking_lot::Mutex;
use serde_json::{Map, Value};

use am_value::js::value::{is_truthy, to_text};

use super::{device, mfa};
use crate::FastMap;
use crate::app::{App, collection};
use crate::consts::status;
use crate::error::Thrown;
use crate::request::ApiRequest;
use crate::sites::{PersonRefused, id_of, written};

/// The collection of the sessions.
pub(crate) const COLLECTION: &str = collection::USER_SESSIONS;

/// The claim of the tokens of the panel which names their session.
pub(crate) const CLAIM: &str = "sid";

/// What a token of a session which ended is answered, with the status 401. The panel signs out when it reads it.
pub(crate) const ENDED: &str = "This session was signed out. Please sign in again.";

/// How many days a session which ended or ran out stays in the list before the store removes it. A device none of the
/// sessions of these days came from is a new one.
pub(crate) const KEPT_DAYS: i64 = 30;

/// The sign in of a password alone.
pub(crate) const PASSWORD: &str = "PASSWORD";

/// A session of a token made before sessions were kept : renewed, not signed in.
pub(crate) const RENEWED: &str = "RENEWED";

/// What marks a cut-off : the document of a person which says that their tokens without a session, signed before
/// it, are refused (`_id` : `cutoff:<id of the person>`).
const CUTOFF: &str = "cutoff";

/// Why a session ended.
pub(crate) mod reason {
    /// The person signed out of it.
    pub(crate) const SIGNED_OUT: &str = "signedOut";
    /// Somebody ended it on the page Active Sessions : `endedBy` says who.
    pub(crate) const ENDED: &str = "ended";
    /// The password of its person changed : its tokens are refused.
    pub(crate) const PASSWORD_CHANGED: &str = "passwordChanged";
    /// Its person was deactivated.
    pub(crate) const DEACTIVATED: &str = "deactivated";
    /// Its person was removed.
    pub(crate) const REMOVED: &str = "removed";
    /// Its tokens ran out.
    pub(crate) const EXPIRED: &str = "expired";
}

/// A day, in milliseconds.
const DAY: i64 = 86_400_000;
/// How often a session which is used is written as used, by one process.
const SEEN_EVERY: Duration = Duration::from_secs(60);
/// The most sessions a process remembers it wrote as used : past them it forgets them all, and writes each once more.
const MOST_SEEN: usize = 10_000;
/// The longest `user-agent` kept.
const LONGEST_AGENT: usize = 512;
/// The most sessions of each tab the page is given.
const MOST_LISTED: usize = 500;
/// The longest id of a session a token may name.
const LONGEST_ID: usize = 64;

/// The work a server does for the page Active Sessions : how many tabs of the panel are open on it, by session
/// ([`tabs_here`]).
pub(crate) const TABS_OPERATION: &str = "SESSION_TABS";
/// How long the servers may take to say how many tabs are open on them.
const TABS_WAIT: Duration = Duration::from_secs(3);
/// What the page says of a session which stands but has no tab of the panel open.
const IDLE: &str = "idle";

const ROOT: &str = "ROOT";
const ADMIN: &str = "ADMIN";

fn sessions(app: &App) -> am_internal_db::Collection<Document> {
    app.meta.database().collection::<Document>(COLLECTION)
}

fn said(error: impl std::fmt::Display) -> Thrown {
    Thrown::exception(error.to_string())
}

/// What a token of a session which ended, or which is not there, is answered when it is renewed.
fn ended() -> Thrown {
    mfa::error(ENDED, status::UNAUTHORIZED)
}

fn now_millis() -> i64 {
    DateTime::now().timestamp_millis()
}

/// The moment `seconds` after `from` (milliseconds).
fn after(from: i64, seconds: f64) -> DateTime {
    #[expect(clippy::cast_possible_truncation, reason = "milliseconds of a date")]
    let more = (seconds * 1000.0) as i64;
    DateTime::from_millis(from.saturating_add(more))
}

/// When the store removes a session which ends or runs out at `end`.
fn removed_after(end: DateTime) -> DateTime {
    DateTime::from_millis(end.timestamp_millis().saturating_add(KEPT_DAYS * DAY))
}

/// The milliseconds of a date of a document, 0 when it has none.
fn millis(value: Option<&Bson>) -> i64 {
    match value {
        Some(Bson::DateTime(date)) => date.timestamp_millis(),
        _ => 0,
    }
}

/// A count a document keeps, 0 when it keeps none.
fn count_of(value: Option<&Bson>) -> i64 {
    let count = value.and_then(am_value::js::value::as_number).filter(|count| count.is_finite()).unwrap_or(0.0);
    #[expect(clippy::cast_possible_truncation, reason = "a count of renewals")]
    let whole = count as i64;
    whole
}

fn text_of(document: &Document, key: &str) -> String {
    document.get(key).filter(|value| is_truthy(value)).map(to_text).unwrap_or_default()
}

/// At most `most` characters, without the ones which control a terminal or a line.
fn cut(text: &str, most: usize) -> String {
    text.chars().filter(|letter| !letter.is_control()).take(most).collect()
}

/// A new id of a session : 16 random bytes, in hexadecimal.
fn new_id() -> String {
    let mut bytes = [0_u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        // Without the random numbers of the system : the ones two new ids are made of.
        let (first, second) = (ObjectId::new().bytes(), ObjectId::new().bytes());
        bytes[..12].copy_from_slice(&first);
        bytes[12..].copy_from_slice(&second[8..]);
    }
    hex::encode(bytes)
}

/// The id of the session of a refresh token made before sessions were kept : the same for the same token, so the tabs
/// which renew it at the same moment share one session.
fn adopted_id(token: &str) -> String {
    let mut hash = am_crypto::hash::sha256_hex(format!("am-panel-session:{token}").as_bytes());
    hash.truncate(32);
    hash
}

fn cutoff_id(person: ObjectId) -> String {
    format!("{CUTOFF}:{}", person.to_hex())
}

/// The account of a person : an admin's own, a developer's admin. The root user has none.
fn account_of(person: &Document) -> Bson {
    let id = match person.get_str("userType").unwrap_or_default() {
        ADMIN => id_of(person.get("_id")),
        ROOT => None,
        _ => id_of(person.get("user")),
    };
    id.map_or(Bson::Null, Bson::ObjectId)
}

/// What a session keeps of the password of its person : the stamp its tokens carry ([`crate::sites::password_stamp`]).
/// A session whose person has another one now ended with the change.
fn stamp_of(app: &App, person: &Document) -> String {
    crate::sites::password_stamp(app, person.get_str("password").ok()).unwrap_or_default()
}

fn user_agent_of(request: &ApiRequest) -> String {
    cut(request.header("user-agent").unwrap_or_default(), LONGEST_AGENT)
}

/// Starts the session of a sign in. Gives its id, which the tokens of the sign in name.
///
/// `method` : how the person proved who they are ([`PASSWORD`], or the second factor). `trusted` : the sign in gave the
/// access token of the server in place of the captcha (a test suite, a program). `valid_for` : how long its refresh token
/// lives, in seconds.
///
/// # Errors
///
/// What the store said.
pub(crate) async fn start(
    app: &App,
    person: &Document,
    request: &ApiRequest,
    method: &str,
    trusted: bool,
    valid_for: f64,
) -> Result<String, Thrown> {
    let Some(user) = id_of(person.get("_id")) else {
        return Err(Thrown::exception("The person who signed in has no id."));
    };
    let address = crate::throttle::address_of(request);
    let agent = user_agent_of(request);
    let device = device::of(&agent);
    let store = sessions(app);
    // A device and an address are new when the person signed in before, from elsewhere : the first sign in of all is
    // no news.
    let earlier = store.count_documents(doc! { "user": user, "kind": { "$exists": false } }).await.map_err(said)?;
    let (new_device, new_address) = if earlier == 0 {
        (false, false)
    } else {
        let known_device =
            store.count_documents(doc! { "user": user, "deviceKey": &device.key }).await.map_err(said)?;
        let known_address = address.is_empty()
            || store
                .count_documents(doc! { "user": user, "$or": [{ "ip": &address }, { "lastIp": &address }] })
                .await
                .map_err(said)?
                > 0;
        (known_device == 0, !known_address)
    };
    let id = new_id();
    let now = now_millis();
    let until = after(now, valid_for);
    let session = doc! {
        "_id": &id,
        "user": user,
        "account": account_of(person),
        "userType": text_of(person, "userType"),
        "name": text_of(person, "name"),
        "email": text_of(person, "email"),
        "createdAt": DateTime::from_millis(now),
        "lastSeenAt": DateTime::from_millis(now),
        "ip": &address,
        "lastIp": &address,
        "userAgent": &agent,
        "browser": &device.browser,
        "os": &device.os,
        "device": device.kind,
        "deviceKey": &device.key,
        "method": method,
        "trusted": trusted,
        "newDevice": new_device,
        "newIp": new_address,
        "refreshes": 0_i32,
        "validUntil": until,
        "passwordStamp": stamp_of(app, person),
        "expireAt": removed_after(until),
    };
    store.insert_one(session).await.map_err(said)?;
    Ok(id)
}

/// Renews a session with its refresh token : it lasts as long as the new tokens do.
///
/// # Errors
///
/// `401` ([`ENDED`]) for a session which ended, which is not there, or which is another person's ; what the store said.
pub(crate) async fn renew(
    app: &App,
    id: &str,
    person: &Document,
    request: &ApiRequest,
    valid_for: f64,
) -> Result<(), Thrown> {
    let Some(user) = id_of(person.get("_id")) else { return Err(ended()) };
    let now = now_millis();
    let until = after(now, valid_for);
    let filter = doc! { "_id": id, "user": user, "kind": { "$exists": false }, "endedAt": { "$exists": false } };
    let update = doc! {
        "$set": {
            "validUntil": until,
            "refreshedAt": DateTime::from_millis(now),
            "lastSeenAt": DateTime::from_millis(now),
            "lastIp": crate::throttle::address_of(request),
            "expireAt": removed_after(until),
        },
        "$inc": { "refreshes": 1_i32 },
    };
    let done = sessions(app).update_one(filter, update).await.map_err(said)?;
    if done.matched_count == 0 {
        return Err(ended());
    }
    Ok(())
}

/// The session of a refresh token made before sessions were kept (`claims` : what it says) : made the first time it is
/// renewed, by the hash of the token, and renewed. Gives its id, which the new tokens name.
///
/// # Errors
///
/// `401` ([`ENDED`]) for a token signed before its person ended every session, or whose session ended since ; what the
/// store said.
pub(crate) async fn adopt(
    app: &App,
    token: &str,
    claims: &Map<String, Value>,
    person: &Document,
    request: &ApiRequest,
    valid_for: f64,
) -> Result<String, Thrown> {
    let Some(user) = id_of(person.get("_id")) else { return Err(ended()) };
    let issued = claims.get("iat").and_then(Value::as_f64);
    if is_cut_off(app, user, issued).await? {
        return Err(ended());
    }
    let id = adopted_id(token);
    let kept = sessions(app).find_one(doc! { "_id": &id }).await.map_err(said)?;
    if kept.is_none() {
        let address = crate::throttle::address_of(request);
        let agent = user_agent_of(request);
        let device = device::of(&agent);
        let now = now_millis();
        // When it began is not known : the token says when it was signed, the last renewal of the sign in.
        #[expect(clippy::cast_possible_truncation, reason = "milliseconds of a date")]
        let created = issued.map_or(now, |issued| (issued * 1000.0) as i64);
        let until = after(now, valid_for);
        let session = doc! {
            "_id": &id,
            "user": user,
            "account": account_of(person),
            "userType": text_of(person, "userType"),
            "name": text_of(person, "name"),
            "email": text_of(person, "email"),
            "createdAt": DateTime::from_millis(created),
            "lastSeenAt": DateTime::from_millis(now),
            "ip": &address,
            "lastIp": &address,
            "userAgent": &agent,
            "browser": &device.browser,
            "os": &device.os,
            "device": device.kind,
            "deviceKey": &device.key,
            "method": RENEWED,
            "trusted": false,
            "newDevice": false,
            "newIp": false,
            "legacy": true,
            "refreshes": 0_i32,
            "validUntil": until,
            "passwordStamp": stamp_of(app, person),
            "expireAt": removed_after(until),
        };
        match sessions(app).insert_one(session).await {
            Ok(_) => return Ok(id),
            // Another tab renewed the same token at the same moment : the session is theirs too, and renewed below.
            Err(error) if error.code() == Some(11000) => {}
            Err(error) => return Err(said(error)),
        }
    }
    renew(app, &id, person, request, valid_for).await?;
    Ok(id)
}

/// Whether the tokens without a session a person signed at `issued` (seconds) are refused : the person ended every
/// session at that moment or after it. A token which says no moment is refused once there is a cut-off.
async fn is_cut_off(app: &App, user: ObjectId, issued: Option<f64>) -> Result<bool, Thrown> {
    let Some(marker) = app.find_one(COLLECTION, doc! { "_id": cutoff_id(user) }).await? else { return Ok(false) };
    let at = millis(marker.get("at"));
    #[expect(clippy::cast_precision_loss, reason = "milliseconds of a date are far below 2^53")]
    let at = at as f64;
    Ok(issued.is_none_or(|issued| issued * 1000.0 <= at))
}

/// Whether the session the token of a person of the panel names stands : the claims of the token, and the person as
/// it is kept now. A token without a session stands, unless its person ended every session after it was signed.
///
/// Read from the cache of the store, which every server drops when a session ends.
///
/// # Errors
///
/// [`ENDED`] for a session which ended, is not there or is another person's ; [`PersonRefused::Gone`] when the store
/// could not be read.
pub(crate) async fn stands(app: &App, claims: &Document, person: &Document) -> Result<(), PersonRefused> {
    let user = id_of(person.get("_id"));
    match claims.get(CLAIM) {
        None | Some(Bson::Null | Bson::Undefined) => {
            let Some(user) = user else { return Ok(()) };
            let issued = claims.get("iat").and_then(am_value::js::value::as_number);
            match is_cut_off(app, user, issued).await {
                Ok(false) => Ok(()),
                Ok(true) => Err(PersonRefused::Text(ENDED)),
                Err(_) => Err(PersonRefused::Gone),
            }
        }
        Some(Bson::String(id)) if !id.is_empty() && id.len() <= LONGEST_ID => {
            let found = app.find_one(COLLECTION, doc! { "_id": id.as_str() }).await.map_err(|_| PersonRefused::Gone)?;
            let stands = found.as_deref().is_some_and(|session| {
                !session.contains_key("endedAt")
                    && !session.contains_key("kind")
                    && user.is_some()
                    && id_of(session.get("user")) == user
            });
            if stands { Ok(()) } else { Err(PersonRefused::Text(ENDED)) }
        }
        Some(_) => Err(PersonRefused::Text(ENDED)),
    }
}

/// The sessions a process wrote as used lately, with the address they were used from.
#[derive(Debug, Default)]
pub(crate) struct Seen {
    last: Mutex<FastMap<String, (Instant, String)>>,
}

impl Seen {
    /// Whether a use of the session `id` from `address` is to be written : once a minute, and at once from another
    /// address.
    fn due(&self, id: &str, address: &str) -> bool {
        let now = Instant::now();
        let mut last = self.last.lock();
        if last.get(id).is_some_and(|(at, from)| now.duration_since(*at) < SEEN_EVERY && from == address) {
            return false;
        }
        if last.len() >= MOST_SEEN && !last.contains_key(id) {
            last.clear();
        }
        last.insert(id.to_owned(), (now, address.to_owned()));
        true
    }
}

/// Notes that the session of a token of the panel was used now, from `address` : what the page shows as its last use.
/// Once a minute at most for each session, in the background, and without dropping the cache of the sessions : nothing
/// of it decides whether a token stands. An agent of a sandbox notes nothing : its server does.
pub(crate) fn seen(app: &App, claims: &Document, address: &str) {
    let Ok(id) = claims.get_str(CLAIM) else { return };
    if id.is_empty() || id.len() > LONGEST_ID || app.agent.is_some() || !app.sessions.due(id, address) {
        return;
    }
    let Some(app) = app.me() else { return };
    let (id, address) = (id.to_owned(), address.to_owned());
    tokio::spawn(async move {
        let filter = doc! { "_id": &id, "endedAt": { "$exists": false } };
        let set = doc! { "$set": { "lastSeenAt": DateTime::now(), "lastIp": &address } };
        if let Err(error) = sessions(&app).update_one(filter, set).await {
            tracing::debug!(%error, "the last use of a session could not be written");
        }
    });
}

/// Ends the sessions a filter finds which did not end yet : when, why, and who ended them. Every server drops what it
/// kept of the sessions, and closes the tabs of the panel whose session ended. Gives how many ended.
async fn end_where(app: &App, filter: Document, why: &str, by: Option<&Document>) -> Result<u64, Thrown> {
    let now = DateTime::now();
    let mut set = doc! { "endedAt": now, "endReason": why, "expireAt": removed_after(now) };
    if let Some(by) = by {
        set.insert("endedBy", by.clone());
    }
    let filter = doc! { "$and": [filter, { "endedAt": { "$exists": false } }, { "kind": { "$exists": false } }] };
    let done = sessions(app).update_many(filter, doc! { "$set": set }).await.map_err(said)?;
    if done.modified_count > 0 {
        written(app, COLLECTION).await;
    }
    Ok(done.modified_count)
}

/// Refuses from now on the tokens without a session of a person : the ones signed before sessions were kept. Kept as
/// long as such a token can live.
async fn cut_off(app: &App, user: ObjectId) -> Result<(), Thrown> {
    let lifetime = super::token_lifetime(app).await?;
    let longest = super::refresh_lifetime(app, lifetime);
    let now = now_millis();
    let marker = doc! {
        "kind": CUTOFF,
        "user": user,
        "at": DateTime::from_millis(now),
        "expireAt": DateTime::from_millis(after(now, longest).timestamp_millis().saturating_add(DAY)),
    };
    sessions(app)
        .update_one(doc! { "_id": cutoff_id(user) }, doc! { "$set": marker })
        .upsert(true)
        .await
        .map_err(said)?;
    written(app, COLLECTION).await;
    Ok(())
}

/// Ends every session of a person but `keep`, and refuses their tokens signed before sessions were kept. Gives how
/// many sessions ended.
///
/// # Errors
///
/// What the store said.
pub(crate) async fn end_all_of(
    app: &App,
    user: ObjectId,
    keep: Option<&str>,
    why: &str,
    by: Option<&Document>,
) -> Result<u64, Thrown> {
    cut_off(app, user).await?;
    let mut filter = doc! { "user": user };
    if let Some(keep) = keep {
        filter.insert("_id", doc! { "$ne": keep });
    }
    end_where(app, filter, why, by).await
}

/// Who ended a session, as the session keeps it : a person of the panel, or the access token of the server.
fn by_of(person: Option<&Document>) -> Document {
    match person {
        Some(person) => doc! {
            "_id": person.get("_id").map(to_text).unwrap_or_default(),
            "name": text_of(person, "name"),
            "userType": text_of(person, "userType"),
        },
        None => doc! { "_id": "", "name": "The access token of the server", "userType": "PROCESS" },
    }
}

/// What a save of a person through the panel ends : every session of a person who was deactivated, and the sessions of a
/// person whose password changed (their tokens are refused already : the sessions say so). `old` : the person before the
/// save ; `by` : what the token of who saved it says.
pub(crate) async fn after_person_saved(app: &App, old: &Document, id: &Bson, by: Option<&Document>) {
    let Some(user) = id_of(Some(id)) else { return };
    let Ok(Some(now)) = super::user_by_id_from_database(app, &Bson::ObjectId(user), false).await else { return };
    let was_active = old.get("active").is_some_and(is_truthy);
    let deactivated = was_active && !now.get("active").is_some_and(is_truthy);
    let password_changed = old.get_str("password").ok() != now.get_str("password").ok();
    let by = by_of(by);
    let ended = if deactivated {
        end_all_of(app, user, None, reason::DEACTIVATED, Some(&by)).await
    } else if password_changed {
        end_where(app, doc! { "user": user }, reason::PASSWORD_CHANGED, Some(&by)).await
    } else {
        return;
    };
    if let Err(error) = ended {
        tracing::warn!(error = %crate::system::indexes::said(&error), "the sessions of a person who changed could not be ended");
    }
}

/// Ends the sessions of a person who was removed, and of the developers of an account which was removed.
pub(crate) async fn after_person_removed(app: &App, person: &Document, by: Option<&Document>) {
    let Some(user) = id_of(person.get("_id")) else { return };
    let filter = doc! { "$or": [{ "user": user }, { "account": user }] };
    if let Err(error) = end_where(app, filter, reason::REMOVED, Some(&by_of(by))).await {
        tracing::warn!(error = %crate::system::indexes::said(&error), "the sessions of a removed person could not be ended");
    }
}

/// `POST /logout` : the person signs out, and their session ends on every server. The refresh token of the session
/// says which one (or its access token, in `authorization`) : a token which ran out ended its session already, and one
/// without a session names none. Answered without a token, as a refresh is : the access token may have run out.
///
/// # Errors
///
/// What the store said.
pub(crate) async fn sign_out(app: &App, request: &ApiRequest) -> Result<Bson, Thrown> {
    let body = request.body.as_document().cloned().unwrap_or_default();
    let token = body
        .get("refreshToken")
        .filter(|token| is_truthy(token))
        .map(to_text)
        .or_else(|| request.header(crate::consts::header::AUTHORIZATION).map(str::to_owned))
        .unwrap_or_default();
    let now = now_millis() / 1000;
    let Ok(Value::Object(claims)) =
        am_crypto::jwt::verify(&token, app.settings.am.pass_jwt.as_bytes(), &app.token_checks(), now)
    else {
        return Ok(Bson::Document(doc! { "signedOut": false }));
    };
    let text = |name: &str| claims.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let (id, user) = (text(CLAIM), id_of(Some(&Bson::String(text("_id")))));
    let Some(user) = user.filter(|_| !id.is_empty() && id.len() <= LONGEST_ID) else {
        return Ok(Bson::Document(doc! { "signedOut": false }));
    };
    let by = doc! { "_id": user.to_hex(), "name": text("name"), "userType": text("userType") };
    let ended = end_where(app, doc! { "_id": &id, "user": user }, reason::SIGNED_OUT, Some(&by)).await?;
    Ok(Bson::Document(doc! { "signedOut": ended > 0 }))
}

/// Whose sessions a person sees and ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    /// Every one : the root user, and the access token of the server.
    All,
    /// The ones of an account : its admin's, and its developers'.
    Account(ObjectId),
    /// Their own : a developer.
    Own(ObjectId),
}

impl Scope {
    /// The filter of the sessions in the scope.
    fn filter(self) -> Document {
        match self {
            Self::All => Document::new(),
            Self::Account(account) => doc! { "account": account },
            Self::Own(person) => doc! { "user": person },
        }
    }

    /// Whether a session is in the scope.
    fn reaches(self, session: &Document) -> bool {
        match self {
            Self::All => true,
            Self::Account(account) => {
                id_of(session.get("account")) == Some(account) || id_of(session.get("user")) == Some(account)
            }
            Self::Own(person) => id_of(session.get("user")) == Some(person),
        }
    }

    /// The filter of the people in the scope, in the collection of the people.
    fn people(self) -> Document {
        match self {
            Self::All => Document::new(),
            Self::Account(account) => doc! { "$or": [{ "_id": account }, { "user": account }] },
            Self::Own(person) => doc! { "_id": person },
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Account(_) => "account",
            Self::Own(_) => "own",
        }
    }
}

/// Who asks the page, as it is kept now.
struct Asking {
    /// The person : none for the access token of the server.
    id: Option<ObjectId>,
    scope: Scope,
    /// The session of the token it asks with.
    current: Option<String>,
    /// Who it is, as an ended session keeps it.
    by: Document,
}

/// Who asks, from what its token says (`None` : the access token of the server), read as the person is kept now : a
/// person who became an admin or the root user since the token was made sees what they are now.
async fn asking(app: &App, claims: Option<&Document>) -> Result<Asking, Thrown> {
    let Some(claims) = claims else {
        return Ok(Asking { id: None, scope: Scope::All, current: None, by: by_of(None) });
    };
    let gone = || mfa::error("Unable to identify the signed in user.", status::UNAUTHORIZED);
    let Some(id) = id_of(claims.get("_id")) else { return Err(gone()) };
    let Some(person) = app.find_one(collection::USERS, doc! { "_id": id, "active": true }).await? else {
        return Err(gone());
    };
    let scope = match person.get_str("userType").unwrap_or_default() {
        ROOT => Scope::All,
        ADMIN => Scope::Account(id),
        _ => Scope::Own(id),
    };
    let current = claims.get_str(CLAIM).ok().filter(|id| !id.is_empty()).map(str::to_owned);
    Ok(Asking { id: Some(id), scope, current, by: by_of(Some(&person)) })
}

/// A person of the scope, as the page shows them.
struct Known {
    name: String,
    email: String,
    user_type: String,
    api_path: String,
    active: bool,
    /// The stamp of their password now ([`stamp_of`]).
    stamp: String,
    /// The admin of a developer.
    admin: Option<ObjectId>,
}

/// The people of a scope, by id.
async fn people_of(app: &App, scope: Scope) -> Result<FastMap<ObjectId, Known>, Thrown> {
    let projection = doc! { "name": 1, "email": 1, "userType": 1, "apiPath": 1, "active": 1, "password": 1, "user": 1 };
    let users = app.meta.database().collection::<Document>(collection::USERS);
    let found = crate::db::all(users.find(scope.people()).projection(projection)).await.map_err(said)?;
    Ok(found
        .iter()
        .filter_map(|person| {
            let id = id_of(person.get("_id"))?;
            let known = Known {
                name: text_of(person, "name"),
                email: text_of(person, "email"),
                user_type: text_of(person, "userType"),
                api_path: text_of(person, "apiPath"),
                active: person.get("active").is_some_and(is_truthy),
                stamp: stamp_of(app, person),
                admin: id_of(person.get("user")),
            };
            Some((id, known))
        })
        .collect())
}

/// What became of a session : `active`, `ended` or `expired`, why it is over, and when.
fn state_of(session: &Document, known: Option<&Known>, now: i64) -> (&'static str, String, i64) {
    let ended_at = millis(session.get("endedAt"));
    let valid_until = millis(session.get("validUntil"));
    let stamp = session.get_str("passwordStamp").unwrap_or_default();
    if ended_at > 0 {
        let why = session.get_str("endReason").unwrap_or(reason::ENDED);
        return ("ended", why.to_owned(), ended_at);
    }
    // What the person became ends the session too, whatever path changed them : their tokens are refused.
    match known {
        None => return ("ended", reason::REMOVED.to_owned(), 0),
        Some(known) if !known.active => return ("ended", reason::DEACTIVATED.to_owned(), 0),
        Some(known) if !stamp.is_empty() && stamp != known.stamp => {
            return ("ended", reason::PASSWORD_CHANGED.to_owned(), 0);
        }
        Some(_) => {}
    }
    if valid_until <= now {
        return ("expired", reason::EXPIRED.to_owned(), valid_until);
    }
    ("active", String::new(), 0)
}

/// A session as the page shows it.
fn shown(session: &Document, people: &FastMap<ObjectId, Known>, now: i64, current: Option<&str>) -> (Document, i64) {
    let id = text_of(session, "_id");
    let user = id_of(session.get("user"));
    let known = user.and_then(|user| people.get(&user));
    let (state, why, ended_at) = state_of(session, known, now);
    let text = |key: &str| text_of(session, key);
    // The account a person works in, by its path : an admin's own, a developer's admin's.
    let account = known.and_then(|known| match known.user_type.as_str() {
        ADMIN => Some(known.api_path.clone()),
        ROOT => None,
        _ => known.admin.and_then(|admin| people.get(&admin)).map(|admin| admin.api_path.clone()),
    });
    let ended_by = match session.get_document("endedBy") {
        Ok(by) => Bson::Document(
            doc! { "id": text_of(by, "_id"), "name": text_of(by, "name"), "userType": text_of(by, "userType") },
        ),
        Err(_) => Bson::Null,
    };
    let (ip, last_ip) = (text("ip"), text("lastIp"));
    let last_seen = millis(session.get("lastSeenAt"));
    let valid_until = millis(session.get("validUntil"));
    let shown = doc! {
        "id": &id,
        "user": user.map(|user| user.to_hex()).unwrap_or_default(),
        "name": known.map_or_else(|| text("name"), |known| known.name.clone()),
        "email": known.map_or_else(|| text("email"), |known| known.email.clone()),
        "userType": known.map_or_else(|| text("userType"), |known| known.user_type.clone()),
        "account": account.unwrap_or_default(),
        "createdAt": millis(session.get("createdAt")),
        "lastSeenAt": last_seen,
        "refreshedAt": millis(session.get("refreshedAt")),
        "refreshes": count_of(session.get("refreshes")),
        "validUntil": valid_until,
        "endedAt": ended_at,
        "state": state,
        "reason": why,
        "endedBy": ended_by,
        "ipNetwork": device::network_of(&ip),
        "lastIpNetwork": device::network_of(&last_ip),
        "ip": ip,
        "lastIp": last_ip,
        "browser": text("browser"),
        "os": text("os"),
        "device": text("device"),
        "userAgent": text("userAgent"),
        "method": text("method"),
        "trusted": session.get("trusted").is_some_and(is_truthy),
        "newDevice": session.get("newDevice").is_some_and(is_truthy),
        "newIp": session.get("newIp").is_some_and(is_truthy),
        "legacy": session.get("legacy").is_some_and(is_truthy),
        "current": current == Some(id.as_str()),
    };
    // The order of the list : the last use of an active session, the end of one which is over.
    let order = match state {
        "active" => last_seen,
        _ if ended_at > 0 => ended_at,
        _ => last_seen,
    };
    (shown, order)
}

/// The conditions of a filter together, without the empty ones.
fn all_of(conditions: Vec<Document>) -> Document {
    let conditions: Vec<Bson> =
        conditions.into_iter().filter(|condition| !condition.is_empty()).map(Bson::Document).collect();
    if conditions.is_empty() {
        Document::new()
    } else {
        doc! { "$and": conditions }
    }
}

/// The tabs of the panel connected to this server, by the session their token names : `{ <id of the session>: <tabs> }`.
/// A tab is a web socket of the panel ; a token made before sessions were kept names none, and is not counted.
pub(crate) fn tabs_here(app: &App) -> Document {
    let mut tabs: FastMap<String, i64> = FastMap::default();
    for client in app.ws_clients.connected() {
        if client.kind() != crate::ws::server::Kind::Browser {
            continue;
        }
        let Some(id) = client.person().and_then(|claims| claims.get_str(CLAIM).ok()) else { continue };
        if id.is_empty() || id.len() > LONGEST_ID {
            continue;
        }
        *tabs.entry(id.to_owned()).or_default() += 1;
    }
    tabs.into_iter().map(|(id, count)| (id, Bson::Int64(count))).collect()
}

/// The tabs of the panel open on every server, by session ([`tabs_here`]), and how many servers did not say : their
/// tabs are not counted.
async fn open_tabs(app: &App) -> (FastMap<String, i64>, usize) {
    let mut tabs: FastMap<String, i64> = FastMap::default();
    let mut add = |found: &Document| {
        for (id, count) in found {
            *tabs.entry(id.clone()).or_default() += count_of(Some(count));
        }
    };
    let Some(app) = app.me() else {
        add(&tabs_here(app));
        return (tabs, 0);
    };
    let asked = doc! { "operationType": TABS_OPERATION };
    let answers = crate::server_ops::on_each_server(&app, &asked, None, TABS_WAIT).await;
    let mut silent = 0;
    for answered in &answers {
        match answered.answer.as_ref().and_then(|answer| answer.get_document("tabs").ok()) {
            Some(found) => add(found),
            None => silent += 1,
        }
    }
    (tabs, silent)
}

/// `POST /sessions` : the sessions the asker sees, in two lists : the active ones, which have a tab of the panel open,
/// and the inactive ones : the ones which stand without a tab open (`idle`), which ended or which ran out. `person` (in
/// the body) : the sessions of one person of the scope only. With the people of the scope, for the filter of the page,
/// and which session is the asker's own. Each session says how many tabs are open with it (`tabs`).
///
/// # Errors
///
/// `401` for a person who is not there ; what the store said.
pub(crate) async fn list(app: &App, request: &ApiRequest, claims: Option<&Document>) -> Result<Bson, Thrown> {
    let asking = asking(app, claims).await?;
    let body = request.body.as_document().cloned().unwrap_or_default();
    let person = id_of(body.get("person")).map_or_else(Document::new, |person| doc! { "user": person });
    let now = now_millis();
    let moment = DateTime::from_millis(now);
    let not_a_marker = doc! { "kind": { "$exists": false } };
    let active_filter = all_of(vec![
        asking.scope.filter(),
        person.clone(),
        not_a_marker.clone(),
        doc! { "endedAt": { "$exists": false } },
        doc! { "validUntil": { "$gt": moment } },
    ]);
    let over_filter = all_of(vec![
        asking.scope.filter(),
        person,
        not_a_marker,
        doc! { "$or": [{ "endedAt": { "$exists": true } }, { "validUntil": { "$lte": moment } }] },
    ]);
    let most = i64::try_from(MOST_LISTED + 1).unwrap_or(i64::MAX);
    let store = sessions(app);
    let found_active =
        crate::db::all(store.find(active_filter).sort(doc! { "lastSeenAt": -1 }).limit(most)).await.map_err(said)?;
    let found_over =
        crate::db::all(store.find(over_filter).sort(doc! { "lastSeenAt": -1 }).limit(most)).await.map_err(said)?;
    let more = found_active.len() > MOST_LISTED || found_over.len() > MOST_LISTED;
    let people = people_of(app, asking.scope).await?;
    let (tabs, silent) = open_tabs(app).await;
    let current = asking.current.as_deref();
    // Each shown session with the moment it is listed by.
    let mut active: Vec<(Document, i64)> = Vec::new();
    let mut over: Vec<(Document, i64)> = Vec::new();
    for session in found_active.iter().take(MOST_LISTED).chain(found_over.iter().take(MOST_LISTED)) {
        let (mut shown, order) = shown(session, &people, now, current);
        let open = tabs.get(shown.get_str("id").unwrap_or_default()).copied().unwrap_or(0);
        let stands = shown.get_str("state").is_ok_and(|state| state == "active");
        // A tab of a session which is over is closed by its server : it is not counted.
        shown.insert("tabs", if stands { open } else { 0 });
        if stands && open > 0 {
            active.push((shown, order));
        } else {
            if stands {
                shown.insert("state", IDLE);
            }
            over.push((shown, order));
        }
    }
    // The latest first.
    active.sort_by_key(|(_, order)| std::cmp::Reverse(*order));
    over.sort_by_key(|(_, order)| std::cmp::Reverse(*order));
    let mut listed: Vec<(ObjectId, &Known)> = people.iter().map(|(id, known)| (*id, known)).collect();
    // The asker first, then by name.
    listed.sort_by(|a, b| {
        let mine = |id: ObjectId| Some(id) == asking.id;
        mine(b.0).cmp(&mine(a.0)).then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase()))
    });
    let shown_people: Vec<Bson> = listed
        .into_iter()
        .map(|(id, known)| {
            let account = match known.user_type.as_str() {
                ADMIN => known.api_path.clone(),
                ROOT => String::new(),
                _ => known
                    .admin
                    .and_then(|admin| people.get(&admin))
                    .map(|admin| admin.api_path.clone())
                    .unwrap_or_default(),
            };
            let hex = id.to_hex();
            let signed_in =
                active.iter().filter(|(session, _)| session.get_str("user").is_ok_and(|user| user == hex)).count();
            Bson::Document(doc! {
                "id": hex, "name": &known.name, "email": &known.email, "userType": &known.user_type,
                "account": account, "active": known.active, "sessions": i64::try_from(signed_in).unwrap_or(i64::MAX),
            })
        })
        .collect();
    Ok(Bson::Document(doc! {
        "now": now,
        "scope": asking.scope.name(),
        "me": asking.id.map(|id| id.to_hex()).unwrap_or_default(),
        "current": asking.current.unwrap_or_default(),
        "keptDays": KEPT_DAYS,
        "more": more,
        "silentServers": i64::try_from(silent).unwrap_or(i64::MAX),
        "people": shown_people,
        "active": active.into_iter().map(|(shown, _)| Bson::Document(shown)).collect::<Vec<_>>(),
        "inactive": over.into_iter().map(|(shown, _)| Bson::Document(shown)).collect::<Vec<_>>(),
    }))
}

/// `POST /sessions/end` : ends one session (`id`) the asker sees. Says whether it was the asker's own.
///
/// # Errors
///
/// `404` for a session the asker does not see ; what the store said.
pub(crate) async fn end(app: &App, request: &ApiRequest, claims: Option<&Document>) -> Result<Bson, Thrown> {
    let asking = asking(app, claims).await?;
    let id = request.body.as_document().map(|body| text_of(body, "id")).unwrap_or_default();
    let found = if id.is_empty() || id.len() > LONGEST_ID {
        None
    } else {
        sessions(app).find_one(doc! { "_id": &id, "kind": { "$exists": false } }).await.map_err(said)?
    };
    // A session of somebody the asker does not see is not there for them : nothing says that it is.
    if !found.as_ref().is_some_and(|session| asking.scope.reaches(session)) {
        return Err(Thrown::not_found("This session is not there any more."));
    }
    let ended = end_where(app, doc! { "_id": &id }, reason::ENDED, Some(&asking.by)).await?;
    let own = asking.current.as_deref() == Some(id.as_str());
    Ok(Bson::Document(doc! { "ended": i64::try_from(ended).unwrap_or(0), "current": own }))
}

/// `POST /sessions/end-others` : ends every session of the asker but the one it asks with.
///
/// # Errors
///
/// `400` for the access token of the server, which has no sessions ; what the store said.
pub(crate) async fn end_others(app: &App, claims: Option<&Document>) -> Result<Bson, Thrown> {
    let asking = asking(app, claims).await?;
    let Some(me) = asking.id else {
        return Err(Thrown::bad_request("The access token of the server has no sessions of its own."));
    };
    let ended = end_all_of(app, me, asking.current.as_deref(), reason::ENDED, Some(&asking.by)).await?;
    Ok(Bson::Document(doc! { "ended": i64::try_from(ended).unwrap_or(0) }))
}

/// `POST /sessions/end-person` : ends every session of a person (`person`) the asker manages : the root user anybody,
/// an admin itself and the developers of its account, a developer itself. Says whether the asker's own sessions ended.
///
/// # Errors
///
/// `400` without a person, `403` for a person the asker does not manage ; what the store said.
pub(crate) async fn end_person(app: &App, request: &ApiRequest, claims: Option<&Document>) -> Result<Bson, Thrown> {
    let asking = asking(app, claims).await?;
    let Some(target) = request.body.as_document().and_then(|body| id_of(body.get("person"))) else {
        return Err(Thrown::bad_request("Please choose a person."));
    };
    let manages = match asking.scope {
        Scope::All => true,
        Scope::Own(me) => target == me,
        Scope::Account(account) => {
            target == account || {
                let person = app.find_one(collection::USERS, doc! { "_id": target }).await?;
                person.is_some_and(|person| id_of(person.get("user")) == Some(account))
            }
        }
    };
    if !manages {
        return Err(Thrown::forbidden("This person is not of your account."));
    }
    let ended = end_all_of(app, target, None, reason::ENDED, Some(&asking.by)).await?;
    Ok(Bson::Document(doc! { "ended": i64::try_from(ended).unwrap_or(0), "current": asking.id == Some(target) }))
}

/// The sessions a filter finds, as the store keeps them, the oldest first : for the tests.
#[cfg(test)]
pub(crate) async fn kept(app: &App, filter: Document) -> Vec<Document> {
    crate::db::all(sessions(app).find(filter).sort(doc! { "createdAt": 1 })).await.unwrap_or_default()
}

#[cfg(test)]
#[path = "sessions_tests.rs"]
mod tests;
