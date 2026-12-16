//! Tokens of API users (`SystemApiCUtils.getToken`).
//!
//! An API user asks for a token with its name and its password (`u`, `p`), and for a new one with the refresh
//! token it got with the last one (`refresh_token`). A token is signed with the secret of the installation, the
//! way the `jsonwebtoken` package signs : the Node.js backend and this one take each other's tokens.
//!
//! Who asks with a wrong name or a wrong password is answered `null`, not an error.
//!
//! A request which names a token generator (`name`) asks for a token of that generator ([`super::generators`]).

use std::sync::Arc;

use am_crypto::jwt::{self, Algorithm, SignOptions};
use am_value::js::date::iso_string;
use am_value::js::value::{is_empty, is_truthy, strict_equals, to_number, to_text};
use bson::{Bson, Document, doc};
use serde_json::{Map, Value};

use super::apis::get;
use super::{generators, plain};
use crate::app::{App, collection};
use crate::consts::status;
use crate::error::{Exception, Outcome, Thrown};
use crate::instance::access;
use crate::request::{ApiRequest, Common};
use crate::throttle::Limit;

/// What a token of an API user says about it : these fields of its document, in the order the document has
/// them.
const CLAIMS: [&str; 6] =
    ["username", "apiUserPasswordChangedAt", "enablePasswordPath", "apiUserPasswordPath", "user", "guid"];
/// What `jsonwebtoken` gives a token which names no lifetime, when the lifetime of its refresh token is counted.
const DEFAULT_LIFETIME: f64 = 3600.0;
pub(super) const NO_ACCESS_TOKEN: &str = "Access tokens are not permitted for token renewal. Please use a valid refresh token to generate a new access token.";

/// The tries at the password of one user from one address a quarter of an hour takes : the try which is one too many
/// is refused before its password is looked at. The address is part of what is counted, unlike the sign in of the
/// admin panel : the users here are often programs, and whoever knows a user name must not be able to stop them from
/// getting their tokens. Higher than for a person, as many workers of one program may ask at the same moment.
const PASSWORD_TRIES: Limit = Limit { name: "token-throttle:user", most: 20, window_seconds: 900 };
/// The requests which may fail from one address in a quarter of an hour, for who tries a few passwords on many users.
/// Far higher than for the admin panel : a website may send the sign ins of all its visitors from one address.
const FAILED_FROM_ADDRESS: Limit = Limit { name: "token-throttle:address", most: 1000, window_seconds: 900 };
const TOO_MANY_TRIES: &str = "Too many failed attempts. Please wait a few minutes and try again.";

/// One try at a password which gives tokens, counted before the password is looked at.
pub(super) struct PasswordTry<'a> {
    app: &'a App,
    address: &'a str,
    user: String,
}

impl<'a> PasswordTry<'a> {
    /// Counts a try at the password of `username` of the account `admin`.
    ///
    /// # Errors
    ///
    /// Too many tries came before this one : its password is not to be looked at.
    pub(super) async fn begin(app: &'a App, admin: &str, username: &str, address: &'a str) -> Outcome<PasswordTry<'a>> {
        // Of one length, whatever is asked for.
        let mut user = am_crypto::hash::sha256_hex(format!("{admin}:{username}:{address}").as_bytes());
        user.truncate(32);
        if FAILED_FROM_ADDRESS.is_full(app, address).await || PASSWORD_TRIES.is_over_with(app, &user).await {
            tracing::warn!(address, user, "a request for a token is refused : too many failed before it");
            return Err(Thrown::error(status::TOO_MANY_REQUESTS, TOO_MANY_TRIES));
        }
        Ok(Self { app, address, user })
    }

    /// The password was the wrong one, or nobody has that name.
    pub(super) async fn failed(&self) {
        FAILED_FROM_ADDRESS.count(self.app, self.address).await;
    }

    /// The password was the right one : the tries before it are forgotten.
    pub(super) async fn passed(&self) {
        PASSWORD_TRIES.forget(self.app, &self.user).await;
    }
}

/// Answers one request for a token, or a list of them.
pub(super) async fn run(app: &Arc<App>, request: &ApiRequest, am: &Common) -> Outcome<Bson> {
    let address = crate::throttle::address_of(request);
    match &request.body {
        Bson::Array(asked) => {
            let mut tokens = Vec::with_capacity(asked.len());
            for one in asked {
                tokens.push(token(app, am, one, &address).await?);
            }
            Ok(Bson::Array(tokens))
        }
        one => token(app, am, one, &address).await,
    }
}

/// What JavaScript throws, with the first line of where : the kind of the error and what it says.
pub(super) fn thrown(kind: &str, message: impl Into<String>) -> Thrown {
    let message = message.into();
    let stack = Some(format!("{kind}: {message}"));
    Thrown::Exception(Box::new(Exception { message, stack, fields: Document::new() }))
}

async fn token(app: &Arc<App>, am: &Common, asked: &Bson, address: &str) -> Outcome<Bson> {
    if matches!(asked, Bson::Null | Bson::Undefined) {
        return Err(thrown("TypeError", "Cannot read properties of null (reading 'name')"));
    }
    let given = |name: &str| asked.as_document().and_then(|asked| asked.get(name)).filter(|value| is_truthy(value));
    if let (Some(name), Bson::Document(asked)) = (given("name"), asked) {
        return generators::token(app, am, asked, name, address).await;
    }
    let nothing_asked = || Thrown::bad_request(plain("AM_00090"));
    if is_empty(asked) {
        return Err(nothing_asked());
    }
    let Some(secret) = access::jwt_secret(app).await? else {
        return Err(thrown("Error", jwt::SignError::MissingSecret.to_string()));
    };
    let Some(admin) = am.user_id() else { return Ok(Bson::Null) };

    if let Some(refresh_token) = given("refresh_token") {
        let refresh_token = to_text(refresh_token);
        let Some(mut claims) = verified(app, &secret, &refresh_token) else { return Ok(Bson::Null) };
        // The API user is looked for in this account only, and one which is switched off gets no new tokens.
        let Some(username) = claims.get("username").and_then(Value::as_str) else { return Ok(Bson::Null) };
        let filter = doc! { "username": username, "user": admin, "active": true };
        let Some(api_user) = app.find_one(collection::API_USERS, filter).await? else { return Ok(Bson::Null) };
        // A token which was made before the password changed is no way to a new one.
        let of_token = claims.get("apiUserPasswordChangedAt").and_then(Value::as_str).unwrap_or_default();
        let of_user = changed_at(api_user.get("apiUserPasswordChangedAt"));
        if of_token.is_empty() || of_user.is_empty() || of_token != of_user {
            return Ok(Bson::Null);
        }
        let lifetime = lifetime_of(app, claims.get("expiresIn").map(bson_of).as_ref()).await?;
        if !claims.get("__isRefreshToken").is_some_and(|flag| is_truthy(&bson_of(flag))) {
            return Err(Thrown::bad_request(NO_ACCESS_TOKEN));
        }
        // What the first signing made of its options is in the payload already.
        for claim in jwt::WRITTEN_BY_SIGN {
            claims.shift_remove(claim);
        }
        return signed(app, &secret, claims, &lifetime);
    }

    let (Some(username), Some(password)) = (given("u"), given("p")) else { return Err(nothing_asked()) };
    // A name is a text. What is none (an object would be a condition for the database) names nobody.
    let username = match username {
        Bson::Document(_) | Bson::Array(_) => return Ok(Bson::Null),
        username => to_text(username),
    };
    let tried = PasswordTry::begin(app, &admin.to_hex(), &username, address).await?;
    // An API user which is switched off gets no tokens : they would be refused when they are used.
    let filter = doc! { "username": username, "user": admin, "active": true };
    let Some(api_user) = app.find_one(collection::API_USERS, filter).await? else {
        tried.failed().await;
        return Ok(Bson::Null);
    };
    let stored = password_of(app, &api_user).await?;
    if !is_truthy(&stored) || !same_password(password, &stored) {
        tried.failed().await;
        return Ok(Bson::Null);
    }
    tried.passed().await;
    let mut claims = Map::new();
    for (name, value) in api_user.iter().filter(|(name, _)| CLAIMS.contains(&name.as_str())) {
        // As `JSON.stringify` writes the value : an id as its text, a date as its ISO text.
        if let Ok(value) = serde_json::from_str::<Value>(&am_value::json::to_string(value)) {
            claims.insert(name.clone(), value);
        }
    }
    let asked_lifetime = asked.as_document().and_then(|asked| asked.get("expiresInSeconds"));
    let lifetime = lifetime_of(app, asked_lifetime).await?;
    signed(app, &secret, claims, &lifetime)
}

/// How long a token this server makes for an API user of an SSR website lives (`crate::ssr`), and how long before its
/// end it is made anew.
const OWN_LIFETIME: i64 = 3_600;
const OWN_RENEWED: i64 = 600;

/// The tokens this server made for API users, by the user and the moment its password changed : the token and when
/// it ends, in seconds since 1970.
static MADE: std::sync::LazyLock<parking_lot::Mutex<std::collections::HashMap<String, (String, i64)>>> =
    std::sync::LazyLock::new(Default::default);

/// A token of an API user, as the token API gives it, made by this server for the calls an SSR website makes as its
/// visitor (`data.apiUser`) : the same claims, signed with the secret of the installation. Kept until ten minutes
/// before its end.
///
/// # Errors
///
/// The secret of the tokens can not be read, or the token can not be signed.
pub(crate) async fn for_api_user(app: &App, api_user: &Document) -> Outcome<Option<String>> {
    let Some(secret) = access::jwt_secret(app).await? else { return Ok(None) };
    let key = format!(
        "{}:{}",
        api_user.get_object_id("_id").map(|id| id.to_hex()).unwrap_or_default(),
        changed_at(api_user.get("apiUserPasswordChangedAt"))
    );
    let now = bson::DateTime::now().timestamp_millis() / 1000;
    if let Some((token, ends)) = MADE.lock().get(&key)
        && *ends - OWN_RENEWED > now
    {
        return Ok(Some(token.clone()));
    }
    let mut claims = Map::new();
    for (name, value) in api_user.iter().filter(|(name, _)| CLAIMS.contains(&name.as_str())) {
        if let Ok(value) = serde_json::from_str::<Value>(&am_value::json::to_string(value)) {
            claims.insert(name.clone(), value);
        }
    }
    #[expect(clippy::cast_precision_loss, reason = "an hour in seconds")]
    let lifetime = Lifetime::Seconds(OWN_LIFETIME as f64);
    let signed = signed(app, &secret, claims, &lifetime)?;
    let token = signed.as_document().and_then(|signed| signed.get_str("token").ok()).map(str::to_owned);
    if let Some(token) = &token {
        let mut made = MADE.lock();
        if made.len() > 10_000 {
            made.clear();
        }
        made.insert(key, (token.clone(), now + OWN_LIFETIME));
    }
    Ok(token)
}

/// Whether a password which was sent is the stored one (`===`) : two texts are compared in a time which says
/// nothing about them ([`am_crypto::hash::same_secret`]), anything else as JavaScript compares it.
fn same_password(sent: &Bson, stored: &Bson) -> bool {
    match (sent, stored) {
        (Bson::String(sent), Bson::String(stored)) => am_crypto::hash::same_secret(sent.as_bytes(), stored.as_bytes()),
        _ => strict_equals(sent, stored),
    }
}

/// The claims of a token this installation signed, when it is still valid (`getPayloadFromJWTToken`).
pub(super) fn verified(app: &App, secret: &str, token: &str) -> Option<Map<String, Value>> {
    let now = bson::DateTime::now().timestamp_millis() / 1000;
    match jwt::verify(token, secret.as_bytes(), &app.token_checks(), now) {
        Ok(Value::Object(claims)) => Some(claims),
        _ => None,
    }
}

/// When a password was changed, as a text (`getStringFromDateOrString`).
fn changed_at(value: Option<&Bson>) -> String {
    match value {
        Some(Bson::DateTime(date)) => iso_string(date.timestamp_millis()).unwrap_or_default(),
        Some(Bson::String(text)) => text.clone(),
        _ => String::new(),
    }
}

pub(super) fn bson_of(value: &Value) -> Bson {
    am_value::json5::from_json(value.clone())
}

/// How long a token lives (`expiresIn` of `jsonwebtoken`) : a number of seconds, or a span of time in words
/// (`2 days`, `10h`), as it was given.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Lifetime {
    /// Seconds.
    Seconds(f64),
    /// Words `ms` reads.
    Words(String),
    /// Something else : `jsonwebtoken` refuses it.
    Other(Bson),
}

/// What `jsonwebtoken` says of an `expiresIn` it can not count with.
const NOT_A_SPAN: &str = "\"expiresIn\" should be a number of seconds or string representing a timespan";

impl Lifetime {
    fn of(value: &Bson) -> Self {
        match value {
            Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_) => Self::Seconds(to_number(value)),
            Bson::String(words) => Self::Words(words.clone()),
            other => Self::Other(other.clone()),
        }
    }

    /// The value, as the payload and the answer carry it.
    fn value(&self) -> Value {
        match self {
            Self::Seconds(seconds) => serde_json::Number::from_f64(*seconds)
                .map(|number| match number.as_f64() {
                    // A whole number is written as one.
                    #[expect(clippy::cast_possible_truncation, reason = "checked to be a whole number in the range")]
                    Some(whole) if whole.fract() == 0.0 && whole.abs() < 9.0e15 => Value::from(whole as i64),
                    _ => Value::Number(number),
                })
                .unwrap_or(Value::Null),
            Self::Words(words) => Value::String(words.clone()),
            Self::Other(other) => serde_json::from_str(&am_value::json::to_string(other)).unwrap_or(Value::Null),
        }
    }

    /// The seconds from the moment of signing to `exp` (`timespan`), or what `jsonwebtoken` throws.
    fn seconds(&self) -> Outcome<f64> {
        match self {
            Self::Seconds(seconds) => Ok(*seconds),
            Self::Words(words) => match span_in_words(words) {
                Some(millis) => Ok((millis / 1000.0).floor()),
                None => Err(thrown("Error", format!("{NOT_A_SPAN} eg: \"1d\", \"20h\", 60"))),
            },
            Self::Other(_) => Err(thrown("Error", NOT_A_SPAN)),
        }
    }

    /// The lifetime of the refresh token : `(expiresIn || 3600) + refreshTokenValidForS`, which writes a span in
    /// words and the seconds next to each other.
    fn longer(&self, more: f64) -> Self {
        if more == 0.0 {
            return self.clone();
        }
        match self {
            Self::Seconds(seconds) => Self::Seconds(if *seconds == 0.0 { DEFAULT_LIFETIME } else { *seconds } + more),
            Self::Words(words) => Self::Words(format!("{words}{}", am_value::js::number::number_to_string(more))),
            Self::Other(other) => {
                Self::Words(format!("{}{}", to_text(other), am_value::js::number::number_to_string(more)))
            }
        }
    }
}

/// A span of time in the words of `ms` (2.1) : `2 days`, `1.5h`, `-3 weeks`, `100` (milliseconds), in
/// milliseconds. `None` for what it does not read.
fn span_in_words(text: &str) -> Option<f64> {
    if text.is_empty() || text.len() > 100 {
        return None;
    }
    // `^(-?(?:\d+)?\.?\d+) *(unit)?$`, without regard to case.
    let bytes = text.as_bytes();
    let mut at = usize::from(bytes.first() == Some(&b'-'));
    let number_start = at;
    while at < bytes.len() && (bytes[at].is_ascii_digit() || bytes[at] == b'.') {
        at += 1;
    }
    let number = &text[number_start..at];
    let (whole, fraction) = number.split_once('.').unwrap_or(("", number));
    let fraction_only = !number.contains('.');
    let valid = if fraction_only {
        !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
    } else {
        whole.bytes().all(|byte| byte.is_ascii_digit())
            && !fraction.is_empty()
            && fraction.bytes().all(|byte| byte.is_ascii_digit())
    };
    if !valid {
        return None;
    }
    let value: f64 = text[..at].parse().ok()?;
    let unit = text[at..].trim_start_matches(' ').to_ascii_lowercase();
    const SECOND: f64 = 1000.0;
    const DAY: f64 = SECOND * 60.0 * 60.0 * 24.0;
    let factor = match unit.as_str() {
        "years" | "year" | "yrs" | "yr" | "y" => DAY * 365.25,
        "weeks" | "week" | "w" => DAY * 7.0,
        "days" | "day" | "d" => DAY,
        "hours" | "hour" | "hrs" | "hr" | "h" => SECOND * 3600.0,
        "minutes" | "minute" | "mins" | "min" | "m" => SECOND * 60.0,
        "seconds" | "second" | "secs" | "sec" | "s" => SECOND,
        "milliseconds" | "millisecond" | "msecs" | "msec" | "ms" | "" => 1.0,
        _ => return None,
    };
    Some(value * factor)
}

/// How long a token lives (`getJWTSignOptions`) : what was asked for, else what the root user set, else the
/// setting of the installation.
pub(super) async fn lifetime_of(app: &App, asked: Option<&Bson>) -> Outcome<Lifetime> {
    if let Some(asked) = asked.filter(|asked| is_truthy(asked)) {
        return Ok(Lifetime::of(asked));
    }
    let root = app.find_one(collection::ROOT_USER_SETTINGS, doc! { "active": true }).await?;
    let of_root = root.as_ref().and_then(|root| root.get("jwtTokenExpiresInSeconds")).filter(|set| is_truthy(set));
    #[expect(clippy::cast_precision_loss, reason = "a number of seconds")]
    Ok(of_root.map_or(Lifetime::Seconds(app.settings.am.jwt_options.expires_in as f64), Lifetime::of))
}

/// The answer to who may have a token : the token, the refresh token which lives a little longer, and how long
/// the token lives (`getTokenResponseObject`).
pub(super) fn signed(app: &App, secret: &str, mut claims: Map<String, Value>, lifetime: &Lifetime) -> Outcome<Bson> {
    let settings = &app.settings.am;
    let algorithm = match settings.jwt_options.algorithm.as_deref() {
        None | Some("") => Algorithm::default(),
        Some(name) => Algorithm::from_name(name).ok_or(Thrown::NotDone("token signed with a pair of keys"))?,
    };
    let options = |expires_in: f64| SignOptions {
        algorithm,
        expires_in: Some(expires_in),
        audience: settings.jwt_options.audience.clone(),
        issuer: Some(settings.jwt_options.issuer.clone()).filter(|issuer| !issuer.is_empty()),
        subject: settings.jwt_options.subject.clone(),
        keyid: settings.jwt_options.keyid.clone(),
        ..SignOptions::default()
    };
    let now = bson::DateTime::now().timestamp_millis() / 1000;
    let sign = |claims: &Map<String, Value>, expires_in: f64| {
        jwt::sign(claims, secret.as_bytes(), &options(expires_in), now)
            .map_err(|error| thrown("Error", error.to_string()))
    };
    let seconds = lifetime.value();
    claims.insert("expiresIn".to_owned(), seconds.clone());
    // A token is no refresh token : what says so is not in it. A refresh token says so where the refresh token
    // it is made from said it (claims written after it stay after it, as `getJWTToken` leaves them), or last.
    let mut of_token = claims.clone();
    of_token.shift_remove("__isRefreshToken");
    let token = sign(&of_token, lifetime.seconds()?)?;
    claims.insert("__isRefreshToken".to_owned(), Value::Bool(true));
    #[expect(clippy::cast_precision_loss, reason = "a number of seconds")]
    let longer = lifetime.longer(settings.refresh_token_valid_for_s as f64);
    let refresh_token = sign(&claims, longer.seconds()?)?;
    Ok(Bson::Document(doc! { "token": token, "refresh_token": refresh_token, "expires_in": bson_of(&seconds) }))
}

/// The password of an API user (`getPasswordForApiUser`) : the one a key of the default secret of its account leads to
/// or, for an API user made before passwords had to be there, the one its document holds, encrypted.
pub(crate) async fn password_of(app: &App, api_user: &Document) -> Outcome<Bson> {
    if !api_user.get("enablePasswordPath").is_some_and(is_truthy) {
        let stored = api_user.get_str("password").unwrap_or_default();
        let plain = am_crypto::fixed_iv::decrypt(stored, &app.settings.am.pass_db_encrypt_decrypt);
        return Ok(plain.map_or(Bson::Undefined, Bson::String));
    }
    let owner = api_user.get("user").cloned().unwrap_or(Bson::Null);
    let secret = app.find_one(collection::SECRETS, doc! { "isDefault": true, "active": true, "user": owner }).await?;
    let keys = match &secret {
        Some(secret) => app.keys_of_secret(secret)?.as_ref().clone().unwrap_or_default(),
        None => Document::new(),
    };
    let path = api_user.get("apiUserPasswordPath").filter(|path| is_truthy(path)).map(to_text).unwrap_or_default();
    // A path is walked a part at a time, into the first item of a list (`GetValueFromSchema`).
    let mut found = Some(Bson::Document(keys));
    for part in path.split('.') {
        found = match found {
            Some(holder @ (Bson::Document(_) | Bson::Array(_))) => get(&holder, part).cloned(),
            _ => None,
        };
        if let Some(Bson::Array(list)) = found {
            found = list.into_iter().next();
        }
    }
    match found.filter(is_truthy) {
        Some(password) => Ok(password),
        None => Err(thrown("Error", format!("Please provide password in path [{path}] in default secret."))),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_span_in_words_is_read_as_ms_reads_it() {
        assert_eq!(span_in_words("2 days"), Some(172_800_000.0));
        assert_eq!(span_in_words("10h"), Some(36_000_000.0));
        assert_eq!(span_in_words("1.5 HOURS"), Some(5_400_000.0));
        assert_eq!(span_in_words(".5s"), Some(500.0));
        assert_eq!(span_in_words("-1d"), Some(-86_400_000.0));
        assert_eq!(span_in_words("60"), Some(60.0));
        assert_eq!(span_in_words("1y"), Some(31_557_600_000.0));
        for refused in ["abc", " 5m", "5m ", "1.", "1.2.3", "5 parsecs", "", "- 5"] {
            assert_eq!(span_in_words(refused), None, "{refused}");
        }
    }

    #[test]
    fn the_refresh_token_of_a_span_in_words_is_no_span() {
        let words = Lifetime::Words("2 days".to_owned());
        assert_eq!(words.seconds().ok(), Some(172_800.0));
        assert_eq!(words.longer(86_400.0), Lifetime::Words("2 days86400".to_owned()));
        assert!(words.longer(86_400.0).seconds().is_err());
        assert_eq!(Lifetime::Seconds(0.0).longer(10.0), Lifetime::Seconds(3610.0));
        assert_eq!(Lifetime::Words("60".to_owned()).seconds().ok(), Some(0.0));
    }

    use super::*;

    /// Asks for the token of the API user of the test, from `address`.
    async fn asked_for(app: &Arc<App>, am: &Common, password: &str, address: &str) -> Outcome<Bson> {
        token(app, am, &Bson::Document(doc! { "u": "reader", "p": password }), address).await
    }

    #[tokio::test]
    async fn passwords_are_tried_a_limited_number_of_times_and_a_user_switched_off_gets_no_token() {
        let Some((app, _root)) = crate::testing::installation("token_tries").await else { return };
        let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
        let admin = crate::testing::person(&app, "ADMIN", "token-tries@example.com", "a password").await;
        let id = bson::oid::ObjectId::parse_str(admin.get_str("_id").expect("an id")).expect("an id");
        let am = Common::of_account(Arc::new(doc! { "_id": id }));
        let users = app.meta.database().collection::<Document>(collection::API_USERS);
        let key = &app.settings.am.pass_db_encrypt_decrypt;
        let password = am_crypto::fixed_iv::encrypt("the password", key).expect("encrypted");
        let user = doc! { "username": "reader", "user": id, "password": password, "active": true };
        users.insert_one(&user).await.expect("saved");
        app.meta.cache().invalidate(collection::API_USERS);

        // A right password forgets the tries before it.
        for _ in 0..PASSWORD_TRIES.most - 1 {
            assert_eq!(asked_for(&app, &am, "wrong", "192.0.2.1").await.expect("answered"), Bson::Null);
        }
        let token = asked_for(&app, &am, "the password", "192.0.2.1").await.expect("answered");
        assert!(token.as_document().is_some_and(|token| token.contains_key("token")), "{token}");

        // Past the limit even the right password is refused, without being looked at.
        for _ in 0..PASSWORD_TRIES.most {
            assert_eq!(asked_for(&app, &am, "wrong", "192.0.2.1").await.expect("answered"), Bson::Null);
        }
        let Err(Thrown::Errors(refused)) = asked_for(&app, &am, "the password", "192.0.2.1").await else {
            panic!("refused")
        };
        assert_eq!(refused[0].get_i32("code").ok(), Some(status::TOO_MANY_REQUESTS));

        // Who tries from elsewhere does not stop the program which has the password.
        let answer = asked_for(&app, &am, "the password", "192.0.2.2").await.expect("answered");
        let refresh = answer.as_document().and_then(|answer| answer.get_str("refresh_token").ok()).expect("a token");
        let refresh = refresh.to_owned();

        // Switched off : neither its password nor its refresh token gives tokens.
        let filter = doc! { "username": "reader", "user": id };
        users.update_one(filter, doc! { "$set": { "active": false } }).await.expect("saved");
        app.meta.cache().invalidate(collection::API_USERS);
        assert_eq!(asked_for(&app, &am, "the password", "192.0.2.3").await.expect("answered"), Bson::Null);
        let asked = Bson::Document(doc! { "refresh_token": refresh });
        assert_eq!(token_of(&app, &am, &asked).await, Bson::Null);
        crate::testing::drop_database(&app).await;
    }

    async fn token_of(app: &Arc<App>, am: &Common, asked: &Bson) -> Bson {
        token(app, am, asked, "192.0.2.3").await.expect("answered")
    }

    #[test]
    fn when_a_password_changed_is_a_text() {
        let date = bson::DateTime::from_millis(1_791_110_232_013);
        assert_eq!(changed_at(Some(&Bson::DateTime(date))), "2026-10-04T10:37:12.013Z");
        assert_eq!(changed_at(Some(&Bson::String("2026-10-04T10:37:12.013Z".to_owned()))), "2026-10-04T10:37:12.013Z");
        assert_eq!(changed_at(Some(&Bson::Int32(5))), "");
        assert_eq!(changed_at(None), "");
    }

    #[test]
    fn the_status_of_a_refused_request_is_a_bad_request() {
        let Thrown::Errors(errors) = Thrown::bad_request(NO_ACCESS_TOKEN) else { panic!("errors") };
        assert_eq!(errors[0].get_i32("code").ok(), Some(status::BAD_REQUEST));
    }
}
