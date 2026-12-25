//! The people of the admin panel (`Users.ts`, `UsersMUtils`, `MfaMUtils`, `CommonApiController.captcha`) :
//! signing in with a captcha and a password, a second factor when the root user asks for one, the tokens of
//! the panel and their renewal, the sessions they belong to, the person who is signed in, the settings of its sandbox.

pub(crate) mod captcha;
pub(crate) mod device;
pub(crate) mod mfa;
pub(crate) mod qr;
pub(crate) mod sessions;
pub(crate) mod totp;

use std::sync::Arc;

use bson::{Bson, Document, doc};
use serde_json::{Map, Value};

use am_value::js::value::{is_truthy, to_text};

use crate::app::{App, collection};
use crate::consts::status;
use crate::error::Thrown;
use crate::request::ApiRequest;
use crate::throttle::Limit;

/// A route of the people of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    /// `GET /settings/get-settings?adminId=` : the settings of the account, with the packages of its sandboxes.
    Settings,
    /// `GET /get-user-info?id=` : the person, encrypted for the browser.
    UserInfo,
    /// `POST /login`
    Login,
    /// `POST /refresh-token`
    RefreshToken,
    /// `POST /captcha`
    Captcha,
    /// `POST /mfa/verify` : the second step of a sign in.
    MfaVerify,
    /// `GET /mfa/status`
    MfaStatus,
    /// `POST /mfa/setup-totp`
    MfaSetupTotp,
    /// `POST /mfa/confirm-totp`
    MfaConfirmTotp,
    /// `POST /mfa/disable-totp`
    MfaDisableTotp,
    /// `POST /mfa/regenerate-recovery-codes`
    MfaRegenerateRecoveryCodes,
    /// `POST /logout` : the session of the token ends.
    Logout,
    /// `POST /sessions` : the sessions the person sees, active and ended (the page Active Sessions).
    Sessions,
    /// `POST /sessions/end` : one session ends.
    EndSession,
    /// `POST /sessions/end-others` : every session of the person but the one it asks with ends.
    EndOtherSessions,
    /// `POST /sessions/end-person` : every session of a person ends.
    EndPersonSessions,
}

impl Name {
    /// The routes which are answered without a token : they are how one gets one, and how one gives it back (the
    /// access token of a sign out may have run out : its refresh token says the session).
    #[must_use]
    pub fn is_public(self) -> bool {
        matches!(self, Self::Login | Self::RefreshToken | Self::Captcha | Self::MfaVerify | Self::Logout)
    }
}

/// Does what a route asks. `person` : what the token of the panel says of who calls, `None` for the token of
/// the process and for the routes without a token.
///
/// # Errors
///
/// What went wrong, as the errors of the answer.
#[am_boxed::boxed]
pub async fn handle(
    app: &Arc<App>,
    request: &ApiRequest,
    name: Name,
    person: Option<&Document>,
) -> Result<Bson, Thrown> {
    match name {
        Name::Captcha => new_captcha(app).await,
        Name::Login => login(app, request).await,
        Name::RefreshToken => refresh_token(app, request).await,
        Name::UserInfo => user_info(app, request, person).await,
        Name::Settings => settings(app, request, person).await,
        Name::Logout => sessions::sign_out(app, request).await,
        Name::Sessions => sessions::list(app, request, person).await,
        Name::EndSession => sessions::end(app, request, person).await,
        Name::EndOtherSessions => sessions::end_others(app, person).await,
        Name::EndPersonSessions => sessions::end_person(app, request, person).await,
        Name::MfaVerify => {
            let body = body_of(request);
            let text = |key: &str| body.get(key).filter(|value| is_truthy(value)).map(to_text).unwrap_or_default();
            let method = text("method");
            let (user, recovery_codes) = mfa::verify_challenge(app, &text("mfaToken"), &method, &text("code")).await?;
            let mut sent = signed_in_from(app, &user, request, &method, false).await?;
            if let Some(codes) = recovery_codes.filter(|codes| !codes.is_empty()) {
                sent.insert("recoveryCodes", codes);
            }
            Ok(Bson::Document(sent))
        }
        Name::MfaStatus => {
            let user = person_of(app, request, person).await?;
            Ok(Bson::Document(mfa::status_of(app, &user).await?))
        }
        Name::MfaSetupTotp => {
            let user = person_of(app, request, person).await?;
            Ok(Bson::Document(mfa::totp_setup(app, &user).await?))
        }
        Name::MfaConfirmTotp => {
            let body = body_of(request);
            let text = |key: &str| body.get(key).filter(|value| is_truthy(value)).map(to_text).unwrap_or_default();
            let user = person_of(app, request, person).await?;
            let codes = mfa::confirm_totp(app, &user, &text("secret"), &text("code")).await?.unwrap_or_default();
            let generated = if codes.is_empty() { Bson::Null } else { Bson::DateTime(bson::DateTime::now()) };
            Ok(Bson::Document(doc! { "recoveryCodes": codes, "generatedAt": generated }))
        }
        Name::MfaDisableTotp => {
            let code = body_of(request).get("code").filter(|value| is_truthy(value)).map(to_text).unwrap_or_default();
            let user = person_of(app, request, person).await?;
            mfa::disable_totp(app, &user, &code).await?;
            Ok(Bson::Document(doc! { "totpEnabled": false }))
        }
        Name::MfaRegenerateRecoveryCodes => {
            let user = person_of(app, request, person).await?;
            let settings = mfa::root_settings(app).await?;
            let policy = mfa::policy(settings.as_deref());
            if !policy.recovery_codes_enabled {
                return Err(mfa::error("Recovery codes are disabled on this deployment.", status::FORBIDDEN));
            }
            let generated_at = bson::DateTime::now();
            let codes = mfa::generate_recovery_codes(app, &user, policy.recovery_codes_count).await?;
            Ok(Bson::Document(doc! { "recoveryCodes": codes, "generatedAt": generated_at }))
        }
    }
}

/// The body of a request as an object, empty when it is something else.
fn body_of(request: &ApiRequest) -> Document {
    request.body.as_document().cloned().unwrap_or_default()
}

/// A value of the query string.
fn query_text(request: &ApiRequest, name: &str) -> Option<String> {
    request.query.as_document().and_then(|query| query.get(name)).map(to_text)
}

/// A new captcha : its picture and the key the sign in sends back (`{ data, key }`). `{ off: true }` when the sign
/// in of this server asks for none ([`captcha::asked`]) : the page then hides the captcha.
async fn new_captcha(app: &App) -> Result<Bson, Thrown> {
    if !captcha::asked(app) {
        return Ok(Bson::Document(doc! { "off": true }));
    }
    let drawn = tokio::task::spawn_blocking(captcha::draw).await.ok().flatten();
    let Some(drawn) = drawn else { return Err(Thrown::exception("The captcha could not be drawn.".to_owned())) };
    let key = captcha::new_key();
    let value = Value::Object(Map::from_iter([("text".to_owned(), Value::String(drawn.text))])).to_string();
    crate::kv::set(app, &captcha::key_of(&key), &value, 3 * 60).await;
    Ok(Bson::Document(doc! { "data": drawn.svg, "key": key }))
}

/// The tries at the password of one person a quarter of an hour takes : the try which is one too many is refused
/// before its password is looked at, and so is every one after it until the quarter of an hour is over. Counted by
/// the email which is asked for, whoever it is and whether such a person is there : what is refused tells nothing
/// about who has an account.
const PASSWORD_TRIES: Limit = Limit { name: "login-throttle:account", most: 10, window_seconds: 900 };
/// The sign ins which may fail from one address in a quarter of an hour : past them every sign in from it is
/// refused. For who tries a few passwords on many people, which no count of one person sees.
const FAILED_FROM_ADDRESS: Limit = Limit { name: "login-throttle:address", most: 100, window_seconds: 900 };
const TOO_MANY_TRIES: &str = "Too many failed sign in attempts. Please wait a few minutes and try again.";

/// The longest email a person is looked for with : what an address of mail can be at most (RFC 5321).
const LONGEST_EMAIL: usize = 320;

/// What is decrypted in place of the password of a person who is not there : such a sign in does the work of any
/// other one, so how long its answer takes tells nothing about who has an account.
const PASSWORD_OF_NOBODY: &str = "6e2f1c0a9b8d7e6f5a4b3c2d1e0f9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d3e2f";

/// The field of a person which says it still has the first password it was given : the default users a file of the
/// settings names (`importDefaultUsers`), with a password used once. Its sign in answers
/// with it, and so do its tokens : the panel then asks for a password of its own before anything else, and every other
/// route refuses those tokens ([`crate::sites`]). A new password takes it away ([`crate::sites::hooks::users`]) : the
/// tokens which said it are refused from then on, as every token made with an old password.
pub(crate) const MUST_CHANGE_PASSWORD: &str = "mustChangePassword";

/// Signs a person in (`UsersMUtils.login`) : the captcha (or the access token of the process, or the captcha
/// the root user set for every sign in), then the password. A person who is not there and a wrong password are
/// both answered with nothing (`data: null`), so the answer tells nothing about which accounts exist.
///
/// A captcha is good for one sign in, whatever comes of it ([`spend_captcha`]), and the passwords tried are counted
/// ([`PASSWORD_TRIES`], [`FAILED_FROM_ADDRESS`]) : neither is asked of who holds the access token of the process,
/// who may do everything already.
async fn login(app: &App, request: &ApiRequest) -> Result<Bson, Thrown> {
    let body = body_of(request);
    let text = |key: &str| body.get(key).filter(|value| is_truthy(value)).map(to_text);
    let sent_captcha = body.get("captcha").map(to_text);
    let trusted = sent_captcha.as_deref().is_some_and(|sent| app.is_access_token(sent));
    // A debug build asks for no captcha ([`captcha::asked`]) : the passwords tried are still counted.
    if !trusted && captcha::asked(app) {
        spend_captcha(app, &text("captchaKey").unwrap_or_default(), sent_captcha.as_deref()).await?;
    }

    let Some(email) = email_of(body.get("email")) else {
        return Err(mfa::error("Please provide a valid email.", status::BAD_REQUEST));
    };
    let (person, address) = (counted_as(&email), crate::throttle::address_of(request));
    if !trusted && (FAILED_FROM_ADDRESS.is_full(app, &address).await || PASSWORD_TRIES.is_over_with(app, &person).await)
    {
        tracing::warn!(address, person, "a sign in is refused : too many failed before it");
        return Err(mfa::error(TOO_MANY_TRIES, status::UNAUTHORIZED));
    }

    let password = text("password").and_then(|sent| super::from_the_panel(app, request.secure, &sent));
    let filter = cast_filter(collection::USERS, &doc! { "email": email.as_str(), "active": true })?;
    let user = app.find_one(collection::USERS, filter).await?;
    // The password is looked at for nobody as it is for somebody ([`has_password`]).
    if !has_password(app, user.as_deref(), password.as_deref()) {
        if !trusted {
            FAILED_FROM_ADDRESS.count(app, &address).await;
        }
        return Ok(Bson::Null);
    }
    let Some(user) = user else { return Ok(Bson::Null) };
    if !trusted {
        PASSWORD_TRIES.forget(app, &person).await;
    }
    if let Some(challenge) = mfa::begin_challenge(app, &user, request).await? {
        return Ok(Bson::Document(doc! { "mfaChallenge": challenge }));
    }
    Ok(Bson::Document(signed_in_from(app, &user, request, sessions::PASSWORD, trusted).await?))
}

/// Checks the captcha of a sign in, and spends it : the text of the captcha is taken out of what is kept by the
/// sign in which names it, before it is compared ([`crate::kv::take`]). A captcha is good for one sign in, whatever
/// its password turns out to be : a captcha which stayed valid after a wrong password let whoever read it once try
/// every password they liked.
///
/// The captcha the root user set for every sign in (`universalLoginCaptcha`) is taken in place of the drawn one.
async fn spend_captcha(app: &App, captcha_key: &str, sent: Option<&str>) -> Result<(), Thrown> {
    let root = mfa::root_settings(app).await?;
    let universal =
        root.as_ref().and_then(|root| root.get("universalLoginCaptcha")).filter(|value| is_truthy(value)).map(to_text);
    let kept =
        if captcha::is_key(captcha_key) { crate::kv::take(app, &captcha::key_of(captcha_key)).await } else { None };
    if kept.is_none() && universal.is_none() {
        return Err(mfa::error("Captcha expired.", status::BAD_REQUEST));
    }
    let drawn = kept
        .as_deref()
        .and_then(|kept| serde_json::from_str::<Value>(kept).ok())
        .and_then(|kept| kept.get("text").and_then(Value::as_str).map(str::to_lowercase));
    let same = |expected: Option<&str>, given: Option<&str>| match (expected, given) {
        (Some(expected), Some(given)) => am_crypto::hash::same_secret(expected.as_bytes(), given.as_bytes()),
        _ => false,
    };
    let fits_drawn = same(drawn.as_deref(), sent.map(str::to_lowercase).as_deref());
    // A stored captcha which can not be read is no captcha : it is never the same as one which was not sent.
    let of_root = universal
        .and_then(|stored| am_crypto::fixed_iv::decrypt(&stored, &app.settings.am.pass_db_encrypt_decrypt).ok())
        .filter(|plain| !plain.is_empty());
    if fits_drawn || same(of_root.as_deref(), sent) {
        return Ok(());
    }
    Err(mfa::error("You have entered an invalid captcha.", status::BAD_REQUEST))
}

/// The email a sign in asks for : a text, without the blanks around it (as the model of the people stores it).
/// `None` for anything else : an object or a list would be a condition for the database
/// (`{ "$regex": "^a" }` : « the first person whose email begins with a »), and what is longer than an email can be
/// is none.
fn email_of(sent: Option<&Bson>) -> Option<String> {
    let Some(Bson::String(sent)) = sent else { return None };
    let email = am_value::js::value::trim(sent);
    (!email.is_empty() && email.chars().count() <= LONGEST_EMAIL).then(|| email.to_owned())
}

/// What the tries at the password of an email are counted under : the same for every way of writing it in capitals
/// and small letters, and of one length whatever is asked for.
fn counted_as(email: &str) -> String {
    let mut hash = am_crypto::hash::sha256_hex(email.to_lowercase().as_bytes());
    hash.truncate(32);
    hash
}

/// Whether `given` is the password of `user`. The stored password is decrypted and compared also for nobody, and
/// compared in a time which says nothing about it ([`am_crypto::hash::same_secret`]).
fn has_password(app: &App, user: Option<&Document>, given: Option<&str>) -> bool {
    let stored = user.map_or(Some(PASSWORD_OF_NOBODY), |user| user.get_str("password").ok());
    let plain =
        stored.and_then(|stored| am_crypto::fixed_iv::decrypt(stored, &app.settings.am.pass_db_encrypt_decrypt).ok());
    let same = am_crypto::hash::same_secret(
        plain.as_deref().unwrap_or_default().as_bytes(),
        given.unwrap_or_default().as_bytes(),
    );
    user.is_some() && plain.is_some() && given.is_some() && same
}

/// A filter of one of API Maker's own collections, cast as mongoose casts it.
pub(crate) fn cast_filter(collection: &str, filter: &Document) -> Result<Document, Thrown> {
    let Some(model) = am_models::model(collection) else { return Ok(filter.clone()) };
    match super::with_models(|context| am_models::filter(&model, filter, context)) {
        Ok(cast) => Ok(cast),
        Err(am_models::Refused::Error(error)) => Err(Thrown::exception(error.message())),
        Err(am_models::Refused::NotModelled(_)) => Ok(filter.clone()),
    }
}

/// What a person who signed in gets : who it is and a pair of tokens (`buildLoginResponseUser`). The object is
/// written as the Node.js backend leaves it after signing both tokens with it : `expiresIn` and
/// `__isRefreshToken` are on it, and the refresh token carries the access token.
///
/// Of the password the tokens and the answer say a stamp ([`super::password_stamp`]), where the Node.js backend
/// wrote the password as the database keeps it : a token is read by whoever holds it.
///
/// `session` : the session the tokens belong to ([`sessions::CLAIM`]), which ends them before they run out. None for
/// a token which belongs to no sign in.
async fn signed_in(app: &App, user: &Document, session: Option<&str>) -> Result<Document, Thrown> {
    let mut claims = Map::new();
    for key in ["_id", "name", "userType", "email", "password", "active", "user"] {
        if key == "password" {
            if let Some(said) = password_for_token(app, user) {
                claims.insert(key.to_owned(), Value::String(said));
            }
            continue;
        }
        let Some(value) = user.get(key).filter(|value| !matches!(value, Bson::Undefined)) else { continue };
        if let Ok(value) = serde_json::from_str::<Value>(&am_value::json::to_string(value)) {
            claims.insert(key.to_owned(), value);
        }
    }
    // Said only of a person who still has its first password : the tokens of the others are as they were.
    if user.get(MUST_CHANGE_PASSWORD).is_some_and(is_truthy) {
        claims.insert(MUST_CHANGE_PASSWORD.to_owned(), Value::Bool(true));
    }
    claims.insert("expiresIn".to_owned(), Value::Null);
    if let Some(session) = session {
        claims.insert(sessions::CLAIM.to_owned(), Value::String(session.to_owned()));
    }
    let lifetime = token_lifetime(app).await?;
    let access = sign(app, &claims, lifetime)?;
    claims.insert("__isRefreshToken".to_owned(), Value::Bool(true));
    claims.insert("accessToken".to_owned(), Value::String(access));
    let refresh = sign(app, &claims, refresh_lifetime(app, lifetime))?;
    let mut sent = Document::new();
    for (key, value) in claims {
        sent.insert(key, am_value::json5::from_json(value));
    }
    sent.insert("refreshToken", refresh);
    Ok(sent)
}

/// A sign in which succeeded : its session ([`sessions::start`]), then the tokens which name it. `method` : how the
/// person proved who they are ; `trusted` : with the access token of the server in place of the captcha.
async fn signed_in_from(
    app: &App,
    user: &Document,
    request: &ApiRequest,
    method: &str,
    trusted: bool,
) -> Result<Document, Thrown> {
    let lifetime = token_lifetime(app).await?;
    let session = sessions::start(app, user, request, method, trusted, refresh_lifetime(app, lifetime)).await?;
    signed_in(app, user, Some(&session)).await
}

/// The access token of the panel for a person, as a sign in gives it : what the tests call the APIs of the account with
/// for the person, the way the panel calls them. It belongs to no session : nobody signed in.
///
/// # Errors
///
/// The settings of the tokens can not be read, or the token can not be signed.
#[cfg(test)]
pub(crate) async fn person_token(app: &App, person: &Document) -> Result<String, Thrown> {
    let signed = signed_in(app, person, None).await?;
    signed.get_str("accessToken").map(str::to_owned).map_err(|_| Thrown::exception("The token could not be signed."))
}

/// What a token says of the password of its person : a stamp ([`super::password_stamp`]).
fn password_for_token(app: &App, person: &Document) -> Option<String> {
    super::password_stamp(app, person.get_str("password").ok().filter(|stored| !stored.is_empty()))
}

/// How long a token of the panel lives (`getJWTSignOptions`) : what the root user set, else the setting of the
/// installation.
pub(crate) async fn token_lifetime(app: &App) -> Result<f64, Thrown> {
    let root = mfa::root_settings(app).await?;
    let of_root = root.as_ref().and_then(|root| root.get("jwtTokenExpiresInSeconds")).filter(|value| is_truthy(value));
    #[expect(clippy::cast_precision_loss, reason = "a number of seconds")]
    Ok(of_root.map_or(app.settings.am.jwt_options.expires_in as f64, am_value::js::value::to_number))
}

/// A refresh token lives longer than its token by `refreshTokenValidForS`.
fn refresh_lifetime(app: &App, lifetime: f64) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "a number of seconds")]
    let more = app.settings.am.refresh_token_valid_for_s as f64;
    (if lifetime == 0.0 { 3600.0 } else { lifetime }) + more
}

/// The options tokens of the panel are signed and checked with (`getJWTSignOptions`).
pub(crate) fn sign_options(app: &App, lifetime: f64) -> am_crypto::jwt::SignOptions {
    use am_crypto::jwt::{Algorithm, SignOptions};
    let options = &app.settings.am.jwt_options;
    let algorithm = match options.algorithm.as_deref() {
        None | Some("") => Algorithm::default(),
        Some(name) => Algorithm::from_name(name).unwrap_or_default(),
    };
    SignOptions {
        algorithm,
        expires_in: Some(lifetime),
        audience: options.audience.clone(),
        issuer: Some(options.issuer.clone()).filter(|issuer| !issuer.is_empty()),
        subject: options.subject.clone(),
        keyid: options.keyid.clone(),
        ..SignOptions::default()
    }
}

/// Signs claims, as they are, with the secret of the panel (`passJWT`).
fn sign(app: &App, claims: &Map<String, Value>, lifetime: f64) -> Result<String, Thrown> {
    let now = bson::DateTime::now().timestamp_millis() / 1000;
    am_crypto::jwt::sign(claims, app.settings.am.pass_jwt.as_bytes(), &sign_options(app, lifetime), now)
        .map_err(|error| Thrown::exception(error.to_string()))
}

/// A new pair of tokens for a refresh token (`getJWTRefreshToken`) : the claims of the refresh token without what
/// its signing wrote, signed again.
///
/// The person of the token is looked at first : tokens are made for a person who is still there, still in use, and
/// has the password the refresh token was made with. A refresh token used to be signed again whatever had become of
/// its person, and its new tokens were refused one request later.
///
/// Then its session : renewed, as long as the new tokens live ([`sessions::renew`]) ; one which ended gives no tokens.
/// A refresh token made before sessions were kept is given one ([`sessions::adopt`]), which the new tokens name.
async fn refresh_token(app: &App, request: &ApiRequest) -> Result<Bson, Thrown> {
    let token = body_of(request).get("refreshToken").filter(|value| is_truthy(value)).map(to_text).unwrap_or_default();
    let now = bson::DateTime::now().timestamp_millis() / 1000;
    let payload = match am_crypto::jwt::verify(&token, app.settings.am.pass_jwt.as_bytes(), &app.token_checks(), now) {
        Ok(payload) => payload,
        Err(error) => {
            let name = match error {
                am_crypto::jwt::VerifyError::Expired => "TokenExpiredError",
                am_crypto::jwt::VerifyError::NotActive => "NotBeforeError",
                _ => "JsonWebTokenError",
            };
            return Err(Thrown::Errors(vec![doc! { "name": name, "message": error.to_string() }]));
        }
    };
    let Value::Object(mut claims) = payload else {
        return Err(Thrown::Errors(vec![doc! { "name": "JsonWebTokenError", "message": "invalid token" }]));
    };
    if !claims.get("__isRefreshToken").is_some_and(|value| is_truthy(&am_value::json5::from_json(value.clone()))) {
        return Err(Thrown::Errors(vec![doc! {
            "code": status::BAD_REQUEST,
            "message": "Access tokens are not permitted for token renewal. Please use a valid refresh token to generate a new access token.",
        }]));
    }
    let person = person_of_claims(app, &claims).await?;
    let lifetime = token_lifetime(app).await?;
    let valid_for = refresh_lifetime(app, lifetime);
    let session = match claims.get(sessions::CLAIM) {
        Some(Value::String(session)) if !session.is_empty() => {
            sessions::renew(app, session, &person, request, valid_for).await?;
            session.clone()
        }
        _ => sessions::adopt(app, &token, &claims, &person, request, valid_for).await?,
    };
    // What the signing of the refresh token wrote, the new signing writes anew : its times, and what the options
    // of the tokens set (a token signed with an audience or a subject could not be renewed while they stayed).
    for claim in am_crypto::jwt::WRITTEN_BY_SIGN {
        claims.shift_remove(claim);
    }
    claims.insert(sessions::CLAIM.to_owned(), Value::String(session));
    // The stamp of the password as it is today : a refresh token made before tokens carried one gives tokens which
    // do. The token which came with the refresh token is no part of the new ones.
    match password_for_token(app, &person) {
        Some(said) => claims.insert("password".to_owned(), Value::String(said)),
        None => claims.shift_remove("password"),
    };
    claims.shift_remove("accessToken");
    claims.insert("expiresIn".to_owned(), Value::Null);
    let mut of_access = claims.clone();
    of_access.shift_remove("__isRefreshToken");
    let access = sign(app, &of_access, lifetime)?;
    claims.insert("__isRefreshToken".to_owned(), Value::Bool(true));
    claims.insert("accessToken".to_owned(), Value::String(access.clone()));
    let refresh = sign(app, &claims, valid_for)?;
    Ok(Bson::Document(doc! { "accessToken": access, "refreshToken": refresh }))
}

/// The person a refresh token was made for, as it is kept now : the one its token for the requests would be taken
/// for ([`super::person_of_token`]).
///
/// # Errors
///
/// `401` for a person who is not there or not in use any more, and for one whose password changed since.
async fn person_of_claims(app: &App, claims: &Map<String, Value>) -> Result<Arc<Document>, Thrown> {
    let gone = || mfa::error("Invalid JWT token provided.", status::UNAUTHORIZED);
    let text = |name: &str| claims.get(name).and_then(Value::as_str).filter(|text| !text.is_empty());
    let (Some(id), Some(email)) = (text("_id"), text("email")) else { return Err(gone()) };
    let Some(person) = app.find_one(collection::USERS, doc! { "email": email, "active": true }).await? else {
        return Err(gone());
    };
    if person.get("_id").map(to_text).as_deref() != Some(id) {
        return Err(gone());
    }
    if !super::is_password_of(app, text("password"), &person) {
        return Err(mfa::error("Password changed.", status::UNAUTHORIZED));
    }
    Ok(person)
}

/// The person who is signed in, encrypted for the browser with the secret of the panel (`getUserInfo`) : it is
/// kept in the local storage of the browser. Its second factors are left out but for counts and dates, and its
/// password altogether : the browser has no use for what the database keeps of it. Inside the encrypted channel of
/// the panel the person is answered as it is.
///
/// A person asks for itself, for the people of its account, and for the account it is a person of ([`reads`]).
async fn user_info(app: &App, request: &ApiRequest, person: Option<&Document>) -> Result<Bson, Thrown> {
    let id = query_text(request, "id").map_or(Bson::Null, Bson::String);
    let filter = cast_filter(collection::USERS, &doc! { "_id": id, "active": true })?;
    let found = app.find_one(collection::USERS, filter).await?;
    if let Some(found) = &found
        && !reads(app, person, found).await?
    {
        return Err(Thrown::forbidden(super::reach::PAGE_OF_OTHER_ACCOUNT));
    }
    let user = found.map(|user| {
        let mut user = (*user).clone();
        mfa::strip_secrets(&mut user);
        user.remove("password");
        user
    });
    if request.secure {
        return Ok(user.map_or(Bson::Null, Bson::Document));
    }
    let text = user.as_ref().map_or_else(|| "null".to_owned(), am_value::json::document_to_string);
    Ok(Bson::String(super::for_the_panel(app, false, &text)?))
}

/// Whether who asks may read a person of the panel : itself and the people of its account
/// ([`super::reach::Reach::holds`]), and the account it is a person of (a developer reads its administrator, whose
/// settings it works with). The root user and the token of the process read everybody.
///
/// Any person who was signed in used to read any other one, of any account, by its id.
async fn reads(app: &App, asking: Option<&Document>, read: &Document) -> Result<bool, Thrown> {
    let asker = super::reach::Asker::of_person(app, asking).await?;
    if asker.reach.holds(super::models::Model::Users, read) {
        return Ok(true);
    }
    let Some(own) = asking.and_then(|asking| super::id_of(asking.get("_id"))) else { return Ok(false) };
    let kept = app.find_one(collection::USERS, doc! { "_id": own }).await?;
    let of_account = kept.as_deref().and_then(|kept| super::id_of(kept.get("user")));
    Ok(of_account.is_some() && of_account == super::id_of(read.get("_id")))
}

/// The person a route of second factors is for (`getRequestUser`) : the one of the token, else the `userId` of
/// the body or of the query (the token of the process carries no person).
async fn person_of(app: &App, request: &ApiRequest, person: Option<&Document>) -> Result<Document, Thrown> {
    let from_token = person.and_then(|person| person.get("_id")).filter(|id| is_truthy(id)).cloned();
    let id = from_token
        .or_else(|| body_of(request).get("userId").filter(|id| is_truthy(id)).cloned())
        .or_else(|| query_text(request, "userId").filter(|id| !id.is_empty()).map(Bson::String));
    let Some(id) = id else { return Err(mfa::error("Unable to identify the signed in user.", status::UNAUTHORIZED)) };
    match user_by_id_from_database(app, &id, true).await? {
        Some(user) => Ok(user),
        None => Err(mfa::error("Unable to identify the signed in user.", status::UNAUTHORIZED)),
    }
}

/// A person read from the database itself, not from what is kept (`MR.findOneFromDB`). `active` : only a person
/// in use. An id which is no id finds nobody.
pub(crate) async fn user_by_id_from_database(app: &App, id: &Bson, active: bool) -> Result<Option<Document>, Thrown> {
    let id = match id {
        Bson::ObjectId(id) => *id,
        Bson::String(text) => match bson::oid::ObjectId::parse_str(text) {
            Ok(id) => id,
            Err(_) => return Ok(None),
        },
        _ => return Ok(None),
    };
    let mut filter = doc! { "_id": id };
    if active {
        filter.insert("active", true);
    }
    let users = app.meta.database().collection::<Document>(collection::USERS);
    users.find_one(filter).await.map_err(|error| Thrown::exception(error.to_string()))
}

/// Sets values of a person (`MR.updateOne` with `$set`) : mongoose adds the time of the change, and every
/// process forgets what it kept of the people.
pub(crate) async fn write_user(app: &App, user: &Document, mut set: Document) -> Result<(), Thrown> {
    let Some(id) = user.get("_id").cloned() else { return Ok(()) };
    set.insert("updatedAt", bson::DateTime::now());
    let users = app.meta.database().collection::<Document>(collection::USERS);
    users
        .update_one(doc! { "_id": id }, doc! { "$set": set })
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    super::written(app, collection::USERS).await;
    Ok(())
}

/// The settings of an account (`getAdminSettingsByUserId`), with the environments of its sandboxes as they are :
/// every family of languages with its runtime, version, packages and Dockerfile, what the account did not set being
/// the default, and what it set for the other runtimes of the family.
///
/// A person asks for the settings of its own account, and of the account it is a person of ([`reads`]).
async fn settings(app: &App, request: &ApiRequest, person: Option<&Document>) -> Result<Bson, Thrown> {
    let id = query_text(request, "adminId").map_or(Bson::Null, Bson::String);
    let filter = cast_filter(collection::USERS, &doc! { "_id": id.clone(), "active": true })?;
    if let Some(account) = app.find_one(collection::USERS, filter).await?
        && !reads(app, person, &account).await?
    {
        return Err(Thrown::forbidden(super::reach::PAGE_OF_OTHER_ACCOUNT));
    }
    Ok(Bson::Document(settings_of(app, id).await?))
}

/// `getAdminSettingsByUserId(id).settings` : the settings of an active account with the environments of its
/// sandboxes (`sandbox.environments.<family>`).
///
/// # Errors
///
/// What the database throws, and the `TypeError` of an account which is not there.
pub(crate) async fn settings_of(app: &App, id: Bson) -> Result<Document, Thrown> {
    let filter = cast_filter(collection::USERS, &doc! { "_id": id, "active": true })?;
    let Some(user) = app
        .meta
        .database()
        .collection::<Document>(collection::USERS)
        .find_one(filter)
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?
    else {
        return Err(Thrown::exception("Cannot read properties of null (reading 'settings')".to_owned()));
    };
    let mut settings = user.get_document("settings").cloned().unwrap_or_default();
    let mut sandbox = settings.get_document("sandbox").cloned().unwrap_or_default();
    let stored = sandbox.get_document("environments").cloned().unwrap_or_default();
    let mut environments = Document::new();
    for family in am_sandbox::Family::ALL {
        let Some(environment) = crate::sandbox_env::environment_of_family(app, &user, family) else { continue };
        let of_family = stored.get_document(family.name()).ok();
        // The packages as they are stored (with the ones switched off), else the ones the environment found.
        let packages: Vec<Bson> = match of_family.and_then(|stored| stored.get_array("packages").ok()) {
            Some(packages) => packages.clone(),
            None => environment
                .packages
                .iter()
                .map(|package| {
                    Bson::Document(doc! { "name": &package.name, "version": &package.version, "active": true })
                })
                .collect(),
        };
        let mut shown = doc! {
            "runtime": environment.runtime.name(),
            "version": environment.version.clone(),
            "packages": packages,
            "dockerfile": environment.dockerfile.unwrap_or_default(),
        };
        // What the account set for the other runtimes of the family, and what the runtime of the family may do and take :
        // the page edits them too, and saves them back. Left out, a save of the page lost them.
        for name in ["runtimes", crate::sandbox_permissions::KEY, crate::sandbox_resources::KEY] {
            if let Some(kept) = of_family.and_then(|stored| stored.get_document(name).ok()) {
                shown.insert(name, kept.clone());
            }
        }
        environments.insert(family.name(), shown);
    }
    sandbox.insert("environments", environments);
    sandbox.remove("dependencies");
    sandbox.remove("dependenciesUI");
    // How many sandboxes of a language every server has (0 : automatic, from the cores of each server), what each
    // server has of its own, and how long an idle sandbox stays (nothing : the time of the installation, 0 : never).
    sandbox.insert("sandboxCount", crate::sandbox_env::count_of_every_server(&user));
    sandbox.insert("servers", crate::sandbox_env::server_settings_of(&user));
    let minutes = sandbox
        .get("removeSandboxInactiveSinceMinutes")
        .and_then(am_value::js::value::as_number)
        .filter(|minutes| minutes.is_finite() && *minutes >= 0.0)
        .map_or(Bson::Null, Bson::Double);
    sandbox.insert("removeSandboxInactiveSinceMinutes", minutes);
    let restart = sandbox
        .get("automaticSandboxRestartInSeconds")
        .filter(|value| !matches!(value, Bson::Null | Bson::Undefined))
        .cloned();
    sandbox.insert("automaticSandboxRestartInSeconds", restart.unwrap_or(Bson::Int32(0)));
    settings.insert("sandbox", sandbox);
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The settings the page of the sandboxes reads are the ones it saves back : what is set for the other runtimes
    /// of a family comes with them (a save of the page lost it before), and the variables saved before do not.
    #[tokio::test]
    async fn the_settings_of_the_sandboxes_are_read_as_the_page_saves_them() {
        let Some((app, _root)) = crate::testing::installation("settings_of_sandboxes").await else { return };
        let id = bson::oid::ObjectId::new();
        let environments = doc! {
            "javascript": {
                "runtime": "node", "version": "22", "env": [{ "name": "TZ", "value": "UTC" }],
                "packages": [{ "name": "lodash", "version": "4.17.21", "active": true }],
                "runtimes": { "bun": { "version": "1.3", "dockerfile": "" } },
            },
        };
        let account = doc! {
            "_id": id, "apiPath": "shop", "userType": "ADMIN", "active": true,
            "settings": { "sandbox": { "environments": environments } },
        };
        app.meta.database().collection::<Document>(collection::USERS).insert_one(account).await.expect("stored");
        let settings = settings_of(&app, Bson::ObjectId(id)).await.expect("the settings");
        let of = |family: &str| {
            settings
                .get_document("sandbox")
                .and_then(|sandbox| sandbox.get_document("environments"))
                .and_then(|environments| environments.get_document(family))
                .cloned()
                .unwrap_or_else(|error| panic!("{family} : {error}"))
        };
        let javascript = of("javascript");
        assert_eq!(
            (javascript.get_str("runtime").ok(), javascript.get_str("version").ok()),
            (Some("node"), Some("22"))
        );
        assert_eq!(
            javascript.get_document("runtimes").ok(),
            Some(&doc! { "bun": { "version": "1.3", "dockerfile": "" } })
        );
        assert!(javascript.get("env").is_none(), "{javascript}");
        // How many sandboxes : nothing said is automatic (0), the idle minutes are the server's, no server has its own.
        let sandbox = settings.get_document("sandbox").expect("the sandboxes");
        assert_eq!(sandbox.get("sandboxCount"), Some(&Bson::Int64(0)));
        assert_eq!(sandbox.get("removeSandboxInactiveSinceMinutes"), Some(&Bson::Null));
        assert_eq!(sandbox.get_array("servers").ok().map(Vec::len), Some(0));

        // An account with a count of every server : what each server has of its own comes as the page edits it.
        let id = bson::oid::ObjectId::new();
        let account = doc! {
            "_id": id, "apiPath": "older", "userType": "ADMIN", "active": true,
            "settings": { "sandbox": {
                "sandboxCount": 3,
                "removeSandboxInactiveSinceMinutes": 0,
                "servers": [{ "server": "one:48246", "name": "one", "sandboxCount": 6, "removeSandboxInactiveSinceMinutes": 1.5 }, { "name": "none" }],
            } },
        };
        app.meta.database().collection::<Document>(collection::USERS).insert_one(account).await.expect("stored");
        let settings = settings_of(&app, Bson::ObjectId(id)).await.expect("the settings");
        let sandbox = settings.get_document("sandbox").expect("the sandboxes");
        assert_eq!(sandbox.get("sandboxCount"), Some(&Bson::Int64(3)));
        assert_eq!(sandbox.get("removeSandboxInactiveSinceMinutes"), Some(&Bson::Double(0.0)), "0 : never");
        assert_eq!(
            sandbox.get_array("servers").ok().cloned(),
            Some(vec![Bson::Document(
                doc! { "server": "one:48246", "name": "one", "sandboxCount": 6_i64, "removeSandboxInactiveSinceMinutes": 1.5 }
            )])
        );
        crate::testing::drop_database(&app).await;
    }
}
