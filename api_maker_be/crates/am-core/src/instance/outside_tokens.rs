//! The tokens of the authentication providers API Maker does not make itself (`TokenValidationUtils`) : AWS
//! Cognito (`cognito-express`), Google (`google-auth-library`), Azure AD (`TokenValidationUtilsAzureAD`), and
//! providers with code of their own, which runs in the sandbox of the account.
//!
//! The public keys the issuers publish are read once an hour (Google : as long as its answer says), and the checks
//! and their messages are the ones of those packages. What a check throws is the error the package throws, as the
//! Node.js backend writes it (`Error.prototype.toJSON` : its own properties, the stack reduced to its first line).

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use am_crypto::jwt::{self, RsaKey, VerifyError, VerifyOptions};
use am_value::js::value::{is_truthy, to_number, to_text};
use bson::{Bson, Document, doc};
use parking_lot::Mutex;
use serde_json::Value;

use crate::app::App;
use crate::error::{Outcome, Thrown};

/// How long the keys an issuer publishes are kept.
const KEEP: Duration = Duration::from_secs(60 * 60);
/// How long reading them may take.
const FETCH_PATIENCE: Duration = Duration::from_secs(30);
/// How long the code of a provider may run (`DEFAULT_UNDICI_TIMEOUT`).
const CODE_TIMEOUT_MS: u64 = 300_000;
/// Where Google publishes its keys.
const GOOGLE_KEYS: &str = "https://www.googleapis.com/oauth2/v3/certs";
/// The issuers of the tokens of Google (`OAuth2Client.ISSUERS_`).
const GOOGLE_ISSUERS: [&str; 2] = ["accounts.google.com", "https://accounts.google.com"];
/// How far ahead a token of Google may expire, and how much the clocks may differ (`MAX_TOKEN_LIFETIME_SECS_`,
/// `CLOCK_SKEW_SECS_`).
const GOOGLE_MOST_LIFETIME: f64 = 86_400.0;
const GOOGLE_CLOCK_SKEW: f64 = 300.0;

/// The keys of a set an issuer publishes, by their ids, and until when they are kept.
struct KeySet {
    keys: HashMap<String, Arc<RsaKey>>,
    until: Instant,
}

/// The sets of keys read, by their addresses.
static KEY_SETS: LazyLock<Mutex<HashMap<String, Arc<KeySet>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The most sets of keys kept : an address is one of an issuer an administrator configured (a user pool, a tenant),
/// and an installation has a few of them. Past these, the sets which are too old go, and then the one which is
/// oldest.
const MOST_KEY_SETS: usize = 64;

/// The sets of keys which are being read, by their addresses : everybody who finds a set too old at the same moment
/// waits for one read of it. Every request with a token of the issuer used to read the set again, all at once, once
/// an hour.
static KEY_READS: LazyLock<am_meta::single_flight::SingleFlight<Result<Arc<KeySet>, KeysFailed>>> =
    LazyLock::new(am_meta::single_flight::SingleFlight::new);

/// A token as an error or a log may show it : a short text as it is (it is no token anybody could use), a long one
/// by its first letters, its length and a hash of it. A message which holds a whole token gives the token to
/// whoever reads the logs : a token another provider would have taken, sent to the wrong one, is still good there.
fn shown_token(token: &str) -> String {
    const SHOWN_WHOLE: usize = 32;
    const SHOWN_OF_A_LONG_ONE: usize = 12;
    let letters = token.chars().count();
    if letters <= SHOWN_WHOLE {
        return token.to_owned();
    }
    let first: String = token.chars().take(SHOWN_OF_A_LONG_ONE).collect();
    let hash = am_crypto::hash::sha256_hex(token.as_bytes());
    format!("{first}… ({letters} characters, SHA-256 {}…)", &hash[..16])
}

/// An error of JavaScript as the Node.js backend writes it : `stack` (its first line), `message`, then what its kind
/// adds.
fn thrown_with(kind: &str, message: impl Into<String>, more: Document) -> Thrown {
    let message = message.into();
    let mut error = doc! { "stack": format!("{kind}: {message}"), "message": message };
    error.extend(more);
    Thrown::Errors(vec![error])
}

fn thrown(kind: &str, message: impl Into<String>) -> Thrown {
    thrown_with(kind, message, Document::new())
}

/// A text which is thrown, as an answer writes it.
fn thrown_text(text: impl Into<String>) -> Thrown {
    Thrown::Errors(vec![doc! { "message": text.into(), "code": crate::consts::status::INTERNAL_SERVER_ERROR }])
}

/// An error of `verifyAzureToken` (`AzureJwtError`) : its code among its properties.
fn azure_thrown(code: &str, message: impl Into<String>) -> Thrown {
    thrown_with("Error", message, doc! { "code": code })
}

/// The error `jsonwebtoken` throws for a refusal of `token` : `name` among its properties, the moment it expired
/// (`expiredAt`) or starts (`date`).
fn jwt_thrown(error: &VerifyError, token: &str, max_age: Option<f64>) -> Thrown {
    let claim = |name: &str| jwt::payload_of(token).and_then(|payload| payload.get(name).and_then(Value::as_f64));
    #[expect(clippy::cast_possible_truncation, reason = "milliseconds of a date")]
    let date = |seconds: Option<f64>| match seconds
        .and_then(|seconds| am_value::js::date::iso_string((seconds * 1000.0) as i64))
    {
        Some(date) => Bson::String(date),
        None => Bson::Null,
    };
    let message = error.to_string();
    let (name, more) = match error {
        VerifyError::Expired => ("TokenExpiredError", doc! { "expiredAt": date(claim("exp")) }),
        VerifyError::MaxAgeExceeded => (
            "TokenExpiredError",
            doc! { "expiredAt": date(claim("iat").zip(max_age).map(|(issued, age)| issued + age)) },
        ),
        VerifyError::NotActive => ("NotBeforeError", doc! { "date": date(claim("nbf")) }),
        _ => ("JsonWebTokenError", Document::new()),
    };
    let mut error = doc! { "stack": format!("{name}: {message}"), "name": name, "message": message };
    error.extend(more);
    Thrown::Errors(vec![error])
}

/// Why none of the providers took a token.
#[derive(Debug, Default)]
pub(crate) struct NotTaken {
    /// What the first provider which failed threw.
    first: Option<Thrown>,
    /// What the first one threw which could not look at the token : the keys of its issuer could not be read, its code could
    /// not be run. Nobody knows whether such a token is good.
    pub(crate) unseen: Option<Thrown>,
}

/// The token checked by the providers of its kind, one after the other (`validateToken`) : what it says, with the
/// provider which took it. `None` when none took it. A provider which fails does not stop the others : what the
/// first one threw is thrown when none took the token.
///
/// # Errors
///
/// What the first provider which failed threw.
pub(crate) async fn verify(
    app: &Arc<App>,
    user: &Document,
    generator_type: &str,
    token: &str,
    providers: &[&Arc<Document>],
) -> Outcome<Option<(Bson, Arc<Document>)>> {
    match check(app, user, generator_type, token, providers).await {
        Ok(taken) => Ok(Some(taken)),
        Err(not_taken) => not_taken.first.map_or(Ok(None), Err),
    }
}

/// [`verify`], which tells a token no provider takes from one a provider could not look at.
///
/// # Errors
///
/// None took it.
pub(crate) async fn check(
    app: &Arc<App>,
    user: &Document,
    generator_type: &str,
    token: &str,
    providers: &[&Arc<Document>],
) -> Result<(Bson, Arc<Document>), NotTaken> {
    let mut not_taken = NotTaken::default();
    for provider in providers.iter().filter(|provider| provider.get_str("generatorType").ok() == Some(generator_type)) {
        let mut no_keys = false;
        let checked = match generator_type {
            "AWS" => aws(token, provider, &mut no_keys).await,
            "GOOGLE" => google(token, provider, &mut no_keys).await,
            "AZURE" => azure(token, provider, &mut no_keys).await,
            "CUSTOM_TOKEN_GENERATOR" => custom(app, user, token, provider).await,
            "SUPABASE" => supabase(app, user, token, provider),
            _ => continue,
        };
        match checked {
            // `decodedObj && !(typeof decodedObj === 'object' && !Object.keys(decodedObj).length)`
            Ok(decoded)
                if is_truthy(&decoded)
                    && !matches!(&decoded, Bson::Document(object) if object.is_empty())
                    && !matches!(&decoded, Bson::Array(items) if items.is_empty()) =>
            {
                return Ok((decoded, Arc::clone(provider)));
            }
            Ok(_) => {}
            Err(thrown) => {
                if no_keys || !matches!(&thrown, Thrown::Errors(errors) if !says_not_now(errors)) {
                    not_taken.unseen.get_or_insert_with(|| thrown.clone());
                }
                not_taken.first.get_or_insert(thrown);
            }
        }
    }
    Err(not_taken)
}

/// Whether the code of a provider says that it can not look at a token right now (it reads its users in a database which is
/// away) : it throws a 503. Anything else it throws refuses the token.
fn says_not_now(errors: &[Document]) -> bool {
    let code = errors.first().and_then(|error| error.get("code"));
    matches!(code, Some(Bson::Int32(crate::consts::status::SERVICE_UNAVAILABLE)))
}

fn text_of(provider: &Document, name: &str) -> Option<String> {
    provider.get(name).filter(|value| is_truthy(value)).map(to_text)
}

/// A value as a template of JavaScript writes it : `undefined` for what is not there.
fn shown(provider: &Document, name: &str) -> String {
    match provider.get(name) {
        None | Some(Bson::Undefined) => "undefined".to_owned(),
        Some(value) => to_text(value),
    }
}

fn seconds_now() -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "milliseconds since 1970 are far below 2^53")]
    let now = crate::instance::now_millis() as f64;
    now / 1000.0
}

fn whole_seconds_now() -> i64 {
    crate::instance::now_millis() / 1000
}

/// What JSON says, as a value of API Maker.
fn bson_of(value: Value) -> Bson {
    am_value::json5::from_json(value)
}

/// The keys of a set, read again when they are older than an hour (or than the answer allows). `retries` : how many
/// more times a failed read is tried.
async fn key_set(url: &str, retries: u32, all_with_certificates: bool) -> Result<Arc<KeySet>, KeysFailed> {
    if let Some(kept) = KEY_SETS.lock().get(url).filter(|kept| kept.until > Instant::now()) {
        return Ok(Arc::clone(kept));
    }
    // One read for all who ask at the same moment. Who asks the same address in another way (more tries, every key
    // with its certificate) reads for itself : what it is answered may be another answer.
    let flight = format!("{retries}\u{1}{all_with_certificates}\u{1}{url}");
    let address = url.to_owned();
    let read =
        KEY_READS.run(&flight, move || async move { read_key_set(&address, retries, all_with_certificates).await });
    read.await.unwrap_or_else(|| Err(KeysFailed::Network("the read of the keys was interrupted".to_owned())))
}

/// Reads the keys of a set from its address, and keeps them.
async fn read_key_set(url: &str, retries: u32, all_with_certificates: bool) -> Result<Arc<KeySet>, KeysFailed> {
    let mut attempt = 0;
    let fetched = loop {
        match crate::fetch::get(url, FETCH_PATIENCE).await {
            Ok(fetched) if fetched.status == 200 => break fetched,
            Ok(fetched) if (500..600).contains(&fetched.status) && attempt < retries => attempt += 1,
            Ok(fetched) => return Err(KeysFailed::Status(fetched.status)),
            Err(_) if attempt < retries => attempt += 1,
            Err(error) => return Err(KeysFailed::Network(error.to_string())),
        }
    };
    let Ok(Value::Object(answer)) = serde_json::from_slice::<Value>(&fetched.body) else {
        return Err(KeysFailed::Invalid);
    };
    let Some(Value::Array(listed)) = answer.get("keys") else { return Err(KeysFailed::Invalid) };
    if all_with_certificates && !listed.iter().all(|key| key.get("x5c").is_some_and(|x5c| !x5c.is_null())) {
        return Err(KeysFailed::Invalid);
    }
    let mut keys = HashMap::new();
    for key in listed {
        let text = |name: &str| key.get(name).and_then(Value::as_str);
        let (Some(id), Some(modulus), Some(exponent)) = (text("kid"), text("n"), text("e")) else { continue };
        if let Some(made) = RsaKey::of_jwk(modulus, exponent) {
            keys.insert(id.to_owned(), Arc::new(made));
        }
    }
    let keep = fetched.max_age.map_or(KEEP, Duration::from_secs);
    let set = Arc::new(KeySet { keys, until: Instant::now() + keep });
    keep_key_set(&mut KEY_SETS.lock(), url, Arc::clone(&set), Instant::now());
    Ok(set)
}

/// Keeps a set of keys under its address, among no more than [`MOST_KEY_SETS`].
fn keep_key_set(sets: &mut HashMap<String, Arc<KeySet>>, url: &str, set: Arc<KeySet>, now: Instant) {
    if !sets.contains_key(url) && sets.len() >= MOST_KEY_SETS {
        sets.retain(|_, kept| kept.until > now);
    }
    if !sets.contains_key(url)
        && sets.len() >= MOST_KEY_SETS
        && let Some(oldest) = sets.iter().min_by_key(|(_, kept)| kept.until).map(|(address, _)| address.clone())
    {
        sets.remove(&oldest);
    }
    sets.insert(url.to_owned(), set);
}

/// Why the keys of a set could not be read.
#[derive(Debug, Clone)]
enum KeysFailed {
    Network(String),
    Status(u16),
    Invalid,
}

impl KeysFailed {
    fn reason(&self) -> String {
        match self {
            Self::Network(error) => error.clone(),
            Self::Status(status) => format!("Request failed with status code {status}"),
            Self::Invalid => "the answer holds no keys".to_owned(),
        }
    }
}

/// How old a token of a user pool of AWS Cognito may be, in seconds : `tokenExpiration || 3600000`, which
/// `jsonwebtoken` reads as seconds (`maxAge`).
fn aws_most_age(provider: &Document) -> f64 {
    provider.get("tokenExpiration").filter(|value| is_truthy(value)).map_or(3_600_000.0, |value| match value {
        Bson::String(text) => text.trim().parse::<f64>().map_or(3_600_000.0, |milliseconds| milliseconds / 1000.0),
        other => to_number(other),
    })
}

/// The moment from which the check of its kind refuses a token one of these providers took, in seconds since
/// 1970 : the `exp` of the token, before it once a pool of AWS finds the token too old, and five minutes after it
/// for Google, which allows the clocks that much. `None` for a token which says no end : time does not refuse it.
///
/// A provider with code of its own says what a token holds, and its code alone knows when it refuses it. The `exp`
/// its code answers is taken for the end of the token when it reads as one : a number of seconds, as a JSON Web
/// Token writes it, which is still to come (the code took the token a moment ago, so an `exp` which is past is
/// something else than its end).
pub(crate) fn ends(generator_type: &str, decoded: &Bson, provider: &Document) -> Option<f64> {
    let Bson::Document(said) = decoded else { return None };
    let seconds =
        |name: &str| said.get(name).and_then(am_value::js::value::as_number).filter(|seconds| seconds.is_finite());
    match generator_type {
        "AWS" => {
            // As `aws` hands it to the check : whole seconds, and none at all for `0`.
            #[expect(clippy::cast_possible_truncation, clippy::cast_precision_loss, reason = "a number of seconds")]
            let most_age = aws_most_age(provider) as i64 as f64;
            let too_old = seconds("iat").filter(|_| most_age != 0.0).map(|issued| issued + most_age);
            match (seconds("exp"), too_old) {
                (Some(expires), Some(too_old)) => Some(expires.min(too_old)),
                (expires, too_old) => expires.or(too_old),
            }
        }
        "GOOGLE" => said
            .get("exp")
            .map(to_number)
            .filter(|expires| expires.is_finite())
            .map(|expires| expires + GOOGLE_CLOCK_SKEW),
        "AZURE" => seconds("exp"),
        "CUSTOM_TOKEN_GENERATOR" => seconds("exp").filter(|expires| *expires > seconds_now()),
        "SUPABASE" => seconds("exp"),
        _ => None,
    }
}

/// A token of a project moved from Supabase (`Bearer ` before it, or not) : a JWT of its users, or one of its API keys
/// (`sb_publishable_…`, `sb_secret_…`, the legacy anon and service_role JWTs) ; its claims, the role first among them.
/// The project a server runs checks it with its own keys, for its own account. Else the provider names the secret
/// which holds the JWT secret of the project (`secretName` : a path of the default secret, or a variable of the
/// environment the account reads) : HS256 tokens are checked with it. `issuer` and `audience` are checked when the
/// provider names them.
fn supabase(app: &Arc<App>, user: &Document, token: &str, provider: &Document) -> Outcome<Bson> {
    let token = token.strip_prefix("Bearer ").or_else(|| token.strip_prefix("bearer ")).unwrap_or(token).trim();
    let now = whole_seconds_now();
    let invalid = || thrown("JsonWebTokenError", "invalid token");
    let account = user.get_object_id("_id").ok();
    let project = account.and_then(|account| crate::env_secrets::project_of(app, &account));
    let claims: serde_json::Map<String, Value> = if let Some(context) = project {
        match context.keys.verify(token, now) {
            Ok(claims) => claims,
            Err(am_crypto::jws::Refused::Expired) => return Err(thrown("TokenExpiredError", "jwt expired")),
            Err(_) => context.keys.api_key(token, now).map(|(_, claims)| claims).ok_or_else(invalid)?,
        }
    } else {
        let Some(name) = text_of(provider, "secretName") else {
            return Err(thrown(
                "Error",
                "The provider names no secret of the JWT secret of the project : 'secretName'.",
            ));
        };
        let Some(account) = account else { return Err(invalid()) };
        let secret = crate::env_secrets::value_of(&crate::env_secrets::of_account(app, &account), &name)
            .and_then(|value| value.as_str().map(str::to_owned))
            .ok_or_else(|| thrown("Error", format!("The secret '{name}' of the provider is not there.")))?;
        let keys = am_crypto::jws::Keys { secret: Some(secret.as_bytes()), public: Vec::new() };
        match am_crypto::jws::verify(token, &keys, now) {
            Ok(claims) => claims,
            Err(am_crypto::jws::Refused::Expired) => return Err(thrown("TokenExpiredError", "jwt expired")),
            Err(_) => return Err(invalid()),
        }
    };
    if let Some(issuer) = text_of(provider, "issuer")
        && claims.get("iss").and_then(Value::as_str) != Some(issuer.as_str())
    {
        return Err(thrown("JsonWebTokenError", format!("jwt issuer invalid. expected: {issuer}")));
    }
    if let Some(audience) = text_of(provider, "audience") {
        let matches = match claims.get("aud") {
            Some(Value::String(aud)) => *aud == audience,
            Some(Value::Array(auds)) => auds.iter().any(|aud| aud.as_str() == Some(audience.as_str())),
            _ => false,
        };
        if !matches {
            return Err(thrown("JsonWebTokenError", format!("jwt audience invalid. expected: {audience}")));
        }
    }
    Ok(bson_of(Value::Object(claims)))
}

/// A token of a user pool of AWS Cognito (`cognito-express`). `no_keys` : whether it is refused because the keys of its issuer
/// could not be read.
async fn aws(token: &str, provider: &Document, no_keys: &mut bool) -> Outcome<Bson> {
    let Some(region) = text_of(provider, "region") else {
        return Err(thrown("TypeError", "AWS Region not specified in constructor"));
    };
    let Some(pool) = text_of(provider, "cognitoUserPoolId") else {
        return Err(thrown("TypeError", "Cognito User Pool ID is not specified in constructor"));
    };
    let Some(token_use) = text_of(provider, "tokenUse") else {
        return Err(thrown("TypeError", "Token use not specified in constructor. Possible values 'access' | 'id'"));
    };
    if token_use != "access" && token_use != "id" {
        return Err(thrown(
            "TypeError",
            "Token use values not accurate in the constructor. Possible values 'access' | 'id'",
        ));
    }
    let expiration = aws_most_age(provider);
    let issuer = format!("https://cognito-idp.{region}.amazonaws.com/{pool}");
    let keys = key_set(&format!("{issuer}/.well-known/jwks.json"), 0, false).await.map_err(|failed| {
        *no_keys = true;
        thrown_text(format!("Unable to generate certificate due to \nAxiosError: {}", failed.reason()))
    })?;

    let (Some(header), Some(payload)) = (jwt::header_of(token), jwt::payload_of(token)) else {
        return Err(thrown("TypeError", "Not a valid JWT token"));
    };
    if payload.get("iss").and_then(Value::as_str) != Some(issuer.as_str()) {
        return Err(thrown("TypeError", "token is not from your User Pool"));
    }
    if payload.get("token_use").and_then(Value::as_str) != Some(token_use.as_str()) {
        return Err(thrown("TypeError", format!("Not an {token_use} token")));
    }
    let key = header.get("kid").and_then(Value::as_str).and_then(|id| keys.keys.get(id));
    let Some(key) = key else { return Err(thrown("TypeError", format!("Invalid {token_use} token"))) };
    #[expect(clippy::cast_possible_truncation, reason = "a number of seconds")]
    let options =
        VerifyOptions { issuer: Some(vec![issuer]), max_age: Some(expiration as i64), ..VerifyOptions::default() };
    jwt::verify_rsa(token, key, &options, whole_seconds_now())
        .map(bson_of)
        .map_err(|error| jwt_thrown(&error, token, Some(expiration)))
}

/// An ID token of Google (`OAuth2Client.verifyIdToken`), for the client of the provider. `no_keys` : see [`aws`].
async fn google(token: &str, provider: &Document, no_keys: &mut bool) -> Outcome<Bson> {
    if token.is_empty() {
        return Err(thrown("Error", "The verifyIdToken method requires an ID Token"));
    }
    let keys = key_set(GOOGLE_KEYS, 0, false).await.map_err(|failed| {
        *no_keys = true;
        thrown("Error", format!("Failed to retrieve verification certificates: {}", failed.reason()))
    })?;
    let segments: Vec<&str> = token.split('.').collect();
    let [envelope_part, payload_part, _] = segments[..] else {
        return Err(thrown("Error", format!("Wrong number of segments in token: {}", shown_token(token))));
    };
    let decoded = |part: &str| {
        // `Buffer.from(part, 'base64')`, which reads the URL-safe alphabet too.
        let bytes = am_value::base64::decode_like_node(part);
        am_value::json::parse(&String::from_utf8_lossy(&bytes))
    };
    let envelope = match decoded(envelope_part) {
        Ok(Bson::Null) => {
            return Err(thrown("Error", format!("Can't parse token envelope: {}", shown_token(envelope_part))));
        }
        Ok(envelope) => envelope,
        Err(error) => {
            let shown = shown_token(envelope_part);
            return Err(thrown("SyntaxError", format!("Can't parse token envelope: {shown}': {error}")));
        }
    };
    let payload = match decoded(payload_part) {
        Ok(Bson::Null) => {
            return Err(thrown("Error", format!("Can't parse token payload: {}", shown_token(payload_part))));
        }
        Ok(payload) => payload,
        Err(_) => {
            return Err(thrown("SyntaxError", format!("Can't parse token payload '{}", shown_token(envelope_part))));
        }
    };
    let json = |value: &Bson| crate::ws::keys::js_json(value);
    let field = |value: &Bson, name: &str| match value {
        Bson::Document(object) => object.get(name).cloned(),
        _ => None,
    };
    let kid = field(&envelope, "kid").map(|kid| to_text(&kid)).unwrap_or_else(|| "undefined".to_owned());
    let Some(key) = keys.keys.get(&kid) else {
        return Err(thrown("Error", format!("No pem found for envelope: {}", json(&envelope))));
    };
    let only_signature = VerifyOptions { ignore_expiration: true, ignore_not_before: true, ..VerifyOptions::default() };
    if jwt::verify_rsa(token, key, &only_signature, whole_seconds_now()).is_err() {
        return Err(thrown("Error", format!("Invalid token signature: {}", shown_token(token))));
    }
    let Some(issued) = field(&payload, "iat").filter(is_truthy) else {
        return Err(thrown("Error", format!("No issue time in token: {}", json(&payload))));
    };
    let Some(expires) = field(&payload, "exp").filter(is_truthy) else {
        return Err(thrown("Error", format!("No expiration time in token: {}", json(&payload))));
    };
    let issued = to_number(&issued);
    if issued.is_nan() {
        return Err(thrown("Error", "iat field using invalid format"));
    }
    let expires = to_number(&expires);
    if expires.is_nan() {
        return Err(thrown("Error", "exp field using invalid format"));
    }
    let now = seconds_now();
    let number = |value: f64| to_text(&Bson::Double(value));
    if expires >= now + GOOGLE_MOST_LIFETIME {
        return Err(thrown("Error", format!("Expiration time too far in future: {}", json(&payload))));
    }
    let (earliest, latest) = (issued - GOOGLE_CLOCK_SKEW, expires + GOOGLE_CLOCK_SKEW);
    if now < earliest {
        return Err(thrown(
            "Error",
            format!("Token used too early, {} < {}: {}", number(now), number(earliest), json(&payload)),
        ));
    }
    if now > latest {
        return Err(thrown(
            "Error",
            format!("Token used too late, {} > {}: {}", number(now), number(latest), json(&payload)),
        ));
    }
    let issuer = field(&payload, "iss");
    if !issuer.as_ref().and_then(Bson::as_str).is_some_and(|issuer| GOOGLE_ISSUERS.contains(&issuer)) {
        let got = issuer.map_or_else(|| "undefined".to_owned(), |issuer| to_text(&issuer));
        return Err(thrown(
            "Error",
            format!("Invalid issuer, expected one of [{}], but got {got}", GOOGLE_ISSUERS.join(",")),
        ));
    }
    let audience = field(&payload, "aud");
    let verified = match provider.get("clientId") {
        None | Some(Bson::Null | Bson::Undefined) => true,
        Some(Bson::Array(clients)) => audience
            .is_some_and(|audience| clients.iter().any(|client| am_value::js::value::strict_equals(client, &audience))),
        Some(client) => audience.is_some_and(|audience| am_value::js::value::strict_equals(client, &audience)),
    };
    if !verified {
        return Err(thrown("Error", "Wrong recipient, payload audience != requiredAudience"));
    }
    Ok(payload)
}

/// A token of Azure AD (`verifyAzureToken`), with the keys of the tenant and the application of the provider. `no_keys` : see
/// [`aws`].
async fn azure(token: &str, provider: &Document, no_keys: &mut bool) -> Outcome<Bson> {
    let url = format!(
        "https://login.microsoftonline.com/{}/discovery/keys?appid={}",
        shown(provider, "tenant"),
        shown(provider, "appId")
    );
    let retries = match provider.get("maxRetries") {
        None | Some(Bson::Null | Bson::Undefined) => 2,
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a small count")]
        Some(value) => to_number(value).max(0.0) as u32,
    };
    if token.is_empty() {
        return Err(azure_thrown("InvalidToken", "Token provided must be a non-empty string"));
    }
    let Some(header) = jwt::header_of(token) else {
        return Err(azure_thrown(
            "TokenNotDecoded",
            "An error occured decoding you JWT. Check that your token is a well-formed JWT",
        ));
    };
    let Some(kid) = header
        .get("kid")
        .filter(|kid| !kid.is_null() && kid.as_str() != Some(""))
        .map(|kid| kid.as_str().map_or_else(|| kid.to_string(), str::to_owned))
    else {
        return Err(azure_thrown(
            "MissingKeyID",
            "The given JWT has no kid. Please double-check it is a valid AzureAD token.",
        ));
    };
    let keys = key_set(&url, retries, true).await.map_err(|failed| {
        *no_keys = true;
        match failed {
            KeysFailed::Invalid => azure_thrown(
                "InvalidDiscoveryResponse",
                format!("API call to discovery URL {url} returned an invalid response"),
            ),
            _ => azure_thrown("ErrorFetchingKeys", "An error occured retrieving public keys from Microsoft API"),
        }
    })?;
    let Some(key) = keys.keys.get(&kid) else {
        return Err(azure_thrown(
            "NotMatchingKey",
            "A key matching your token kid cannot  be found in Microsoft public keys",
        ));
    };
    let listed = |name: &str| match provider.get(name) {
        Some(Bson::String(one)) if !one.is_empty() => Some(vec![one.clone()]),
        Some(Bson::Array(many)) => Some(many.iter().map(to_text).collect()),
        _ => None,
    };
    let options = VerifyOptions { audience: listed("audience"), issuer: listed("issuer"), ..VerifyOptions::default() };
    jwt::verify_rsa(token, key, &options, whole_seconds_now())
        .map(bson_of)
        .map_err(|error| azure_thrown("JsonWebTokenError", error.to_string()))
}

/// A token checked by the code of its provider (`executeScriptValidateToken`) : what the code answers.
async fn custom(app: &Arc<App>, user: &Document, token: &str, provider: &Document) -> Outcome<Bson> {
    let category = "CUSTOM_TOKEN_VALIDATOR_FUN";
    let text = am_sandbox::Text::from(provider.get_str("customTokenValidatorFunJS").unwrap_or_default());
    let user_text = user.get("_id").map(to_text).unwrap_or_default();
    let run = crate::code::CodeToRun {
        code: am_sandbox::Code {
            api_category: category.to_owned(),
            code: text.clone(),
            hash: Some(crate::lean::hash_of(&user_text, &text)),
            source_map: provider.get_str("customTokenValidatorFunMap").ok().map(Into::into),
            kind: None,
            name: None,
            source_file: None,
            do_not_return_on_output: false,
        },
        native: Bson::Boolean(provider.get("runOnNativeProcess").is_some_and(is_truthy)),
        language: crate::code::language_of(provider),
        runtime: crate::code::runtime_of(provider),
        separate: None,
    };
    let req = doc! { "body": { "token": token }, "params": {}, "query": {} };
    let mut exchange = crate::code::Exchange {
        req,
        res: Document::new(),
        waited_ms: 0,
        as_is: false,
        quiet: false,
        ..crate::code::Exchange::default()
    };
    crate::code::run(app, category, user, &[run], &mut exchange, CODE_TIMEOUT_MS).await?;
    Ok(exchange.res.get("output").cloned().unwrap_or(Bson::Undefined))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_ends_when_the_check_of_its_kind_refuses_it() {
        let plain = Document::new();
        let said = Bson::Document;
        // Azure : its `exp`.
        assert_eq!(
            ends("AZURE", &said(doc! { "exp": 2_000_000_000_i64, "iat": 1_999_996_400_i64 }), &plain),
            Some(2_000_000_000.0)
        );
        assert_eq!(ends("AZURE", &said(doc! { "exp": 2_000_000_000.5 }), &plain), Some(2_000_000_000.5));
        assert_eq!(ends("AZURE", &said(doc! { "sub": "1" }), &plain), None);
        // Google : five minutes after its `exp`, which its check reads as a number however it is written.
        assert_eq!(ends("GOOGLE", &said(doc! { "exp": 2_000_000_000_i64 }), &plain), Some(2_000_000_300.0));
        assert_eq!(ends("GOOGLE", &said(doc! { "exp": "2000000000" }), &plain), Some(2_000_000_300.0));
        assert_eq!(ends("GOOGLE", &said(doc! { "exp": "soon" }), &plain), None);
        assert_eq!(ends("GOOGLE", &said(doc! { "iat": 2_000_000_000_i64 }), &plain), None);
        // AWS : its `exp`, or the moment it is older than its pool lets a token be, whichever comes first.
        let token = said(doc! { "exp": 2_000_003_600_i64, "iat": 2_000_000_000_i64 });
        assert_eq!(
            ends("AWS", &token, &plain),
            Some(2_000_003_600.0),
            "a thousand hours when the provider says nothing"
        );
        assert_eq!(ends("AWS", &token, &doc! { "tokenExpiration": 600 }), Some(2_000_000_600.0));
        assert_eq!(
            ends("AWS", &token, &doc! { "tokenExpiration": "600000" }),
            Some(2_000_000_600.0),
            "a text is milliseconds"
        );
        assert_eq!(
            ends("AWS", &token, &doc! { "tokenExpiration": 600.9 }),
            Some(2_000_000_600.0),
            "whole seconds, as the check takes them"
        );
        assert_eq!(ends("AWS", &token, &doc! { "tokenExpiration": 7200 }), Some(2_000_003_600.0));
        assert_eq!(
            ends("AWS", &token, &doc! { "tokenExpiration": { "hours": 1 } }),
            Some(2_000_003_600.0),
            "an age which is no number is no age"
        );
        assert_eq!(
            ends("AWS", &said(doc! { "iat": 2_000_000_000_i64 }), &doc! { "tokenExpiration": 600 }),
            Some(2_000_000_600.0)
        );
        assert_eq!(
            ends("AWS", &said(doc! { "exp": 2_000_003_600_i64 }), &doc! { "tokenExpiration": 600 }),
            Some(2_000_003_600.0)
        );
        assert_eq!(ends("AWS", &said(doc! { "sub": "1" }), &plain), None);
        // Code of its own : the `exp` it answers, when it reads as the end of a token.
        let soon = seconds_now() + 3600.0;
        assert_eq!(ends("CUSTOM_TOKEN_GENERATOR", &said(doc! { "exp": soon, "name": "Ada" }), &plain), Some(soon));
        // A span, a moment which is past, a text, nothing : the code took the token, and says no end of it.
        for answered in [
            doc! { "exp": 3600 },
            doc! { "exp": seconds_now() - 1.0 },
            doc! { "exp": "2030-01-01" },
            doc! { "exp": f64::NAN },
            doc! { "name": "Ada" },
        ] {
            assert_eq!(ends("CUSTOM_TOKEN_GENERATOR", &said(answered.clone()), &plain), None, "{answered}");
        }
        // What is no object says nothing, and so does a kind which is none of these.
        for kind in ["AWS", "GOOGLE", "AZURE", "CUSTOM_TOKEN_GENERATOR"] {
            for decoded in [
                Bson::String("a user".to_owned()),
                Bson::Boolean(true),
                Bson::Int64(2_000_000_000),
                Bson::Array(vec![Bson::Int32(1)]),
            ] {
                assert_eq!(ends(kind, &decoded, &plain), None, "{kind} {decoded:?}");
            }
        }
        assert_eq!(ends("DB_TOKEN_GENERATOR", &said(doc! { "exp": soon }), &plain), None);
    }

    #[test]
    fn a_long_token_is_shown_by_its_start_and_a_hash_only() {
        // What is short is no token anybody could use : it is shown as it is, as the packages show it.
        for short in ["", "abc", "not.a.token", &"x".repeat(32)] {
            assert_eq!(shown_token(short), short);
        }
        let token = format!("eyJhbGciOiJSUzI1NiJ9.{}.{}", "p".repeat(200), "the-signature-nobody-may-read");
        let shown = shown_token(&token);
        assert!(shown.starts_with("eyJhbGciOiJS… ("), "{shown}");
        assert!(shown.contains(&format!("{} characters", token.len())), "{shown}");
        assert!(shown.contains(&am_crypto::hash::sha256_hex(token.as_bytes())[..16]), "{shown}");
        assert!(!shown.contains("signature") && !shown.contains("ppp") && shown.len() < 80, "{shown}");
        // The same token is shown the same way, another one another way : a log still tells them apart.
        assert_eq!(shown, shown_token(&token));
        assert_ne!(shown, shown_token(&format!("{token}x")));
        // Letters of several bytes are counted as letters, and cut between them.
        let wide = "é".repeat(40);
        assert!(shown_token(&wide).starts_with(&format!("{}… (40 characters", "é".repeat(12))));
    }

    #[test]
    fn no_more_sets_of_keys_are_kept_than_an_installation_has_issuers() {
        let now = Instant::now();
        let set = |seconds: u64| Arc::new(KeySet { keys: HashMap::new(), until: now + Duration::from_secs(seconds) });
        let mut sets = HashMap::new();
        for at in 0..MOST_KEY_SETS {
            keep_key_set(&mut sets, &format!("https://issuer-{at}/keys"), set(3600 + at as u64), now);
        }
        assert_eq!(sets.len(), MOST_KEY_SETS);
        // A set which is kept again takes the place it has.
        keep_key_set(&mut sets, "https://issuer-5/keys", set(7200), now);
        assert_eq!(sets.len(), MOST_KEY_SETS);
        // One more : the oldest one makes room.
        keep_key_set(&mut sets, "https://one-more/keys", set(3600), now);
        assert_eq!(sets.len(), MOST_KEY_SETS);
        assert!(!sets.contains_key("https://issuer-0/keys") && sets.contains_key("https://issuer-5/keys"));
        // The sets which are too old all go at once, when room is needed.
        let later = now + Duration::from_secs(3600 + 30);
        keep_key_set(&mut sets, "https://another/keys", set(9000), later);
        assert!(sets.len() < MOST_KEY_SETS / 2 + 4, "{}", sets.len());
        assert!(sets.contains_key("https://another/keys") && sets.contains_key("https://issuer-5/keys"));
    }

    /// Every request with a token of an issuer read its keys again once they were an hour old, all at the same
    /// moment.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_keys_of_an_issuer_are_read_once_for_all_who_ask_together() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.expect("a free port");
        let address = listener.local_addr().expect("its address");
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = Arc::clone(&asked);
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else { return };
                counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                tokio::spawn(async move {
                    let mut request = [0_u8; 1024];
                    let _ = socket.read(&mut request).await;
                    // An issuer which takes its time : everybody who asks meanwhile waits for this one answer.
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    let body = r#"{"keys":[{"kid":"k1","n":"AQAB","e":"AQAB"}]}"#;
                    let answer = format!(
                        "HTTP/1.1 200 OK\r\nCache-Control: max-age=1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(answer.as_bytes()).await;
                });
            }
        });
        let url = format!("http://{address}/keys");
        let together = |url: String| async move {
            let asking: Vec<_> = (0..40)
                .map(|_| {
                    tokio::spawn({
                        let url = url.clone();
                        async move {
                            key_set(&url, 0, false)
                                .await
                                .map(|set| Arc::as_ptr(&set) as usize)
                                .map_err(|failed| failed.reason())
                        }
                    })
                })
                .collect();
            let mut sets = Vec::new();
            for one in asking {
                sets.push(one.await.expect("asked").expect("the keys"));
            }
            sets
        };
        let sets = together(url.clone()).await;
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1, "one read for the forty who asked");
        assert!(sets.iter().all(|set| *set == sets[0]), "and one set for all of them");
        // While the keys are fresh nobody reads them.
        assert!(key_set(&url, 0, false).await.is_ok());
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1);
        // Once they are too old (the issuer said a second), one read again, for everybody.
        tokio::time::sleep(Duration::from_millis(1200)).await;
        together(url.clone()).await;
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 2);
        // An issuer which is not there fails for everybody who asked, and is asked again the next time.
        let nowhere = "http://127.0.0.1:1/keys";
        let (first, second) = tokio::join!(key_set(nowhere, 0, false), key_set(nowhere, 0, false));
        assert!(first.is_err() && second.is_err());
        KEY_SETS.lock().remove(&url);
    }

    #[tokio::test]
    async fn a_token_which_is_no_token_is_refused_in_the_words_of_each_package() {
        let without_use =
            doc! { "generatorType": "AWS", "region": "us-east-1", "cognitoUserPoolId": "pool", "tokenUse": "both" };
        let error = |thrown: Thrown| match thrown {
            Thrown::Errors(errors) => {
                let first = errors.into_iter().next().unwrap_or_default();
                (
                    first.get_str("message").unwrap_or_default().to_owned(),
                    first.get_str("stack").unwrap_or_default().to_owned(),
                )
            }
            other => (format!("{other:?}"), String::new()),
        };
        assert_eq!(
            error(super::aws("x", &without_use, &mut false).await.expect_err("refused")).0,
            "Token use values not accurate in the constructor. Possible values 'access' | 'id'"
        );
        let azure = doc! { "generatorType": "AZURE", "tenant": "t", "appId": "a" };
        assert_eq!(
            error(super::azure("", &azure, &mut false).await.expect_err("refused")).0,
            "Token provided must be a non-empty string"
        );
        assert_eq!(
            error(super::azure("not.a.token", &azure, &mut false).await.expect_err("refused")).0,
            "An error occured decoding you JWT. Check that your token is a well-formed JWT"
        );
    }
}

/// The provider of the users of a project moved from Supabase : with the project's own keys on the server which runs
/// the project, else with the JWT secret its `secretName` names.
#[cfg(test)]
mod supabase_tests {
    use std::sync::Arc;

    use bson::{Bson, doc, oid::ObjectId};
    use serde_json::{Value, json};

    use super::verify;

    const SECRET: &str = "a-jwt-secret-of-the-project-with-enough-letters";

    fn signed(claims: &Value, secret: &str) -> String {
        am_crypto::jws::sign_hs256(claims.as_object().unwrap(), secret.as_bytes())
    }

    fn role_of(found: &Option<(Bson, Arc<bson::Document>)>) -> Option<String> {
        found.as_ref().and_then(|(decoded, _)| decoded.as_document()?.get_str("role").ok().map(str::to_owned))
    }

    #[tokio::test]
    async fn a_token_is_checked_with_the_secret_the_provider_names() {
        let (app, _root) =
            crate::testing::app_with(&[("am__secretsFromEnvironment", "SB_*"), ("SB_JWT_SECRET", SECRET)]).await;
        let user = doc! { "_id": ObjectId::new(), "apiPath": "shop" };
        let provider = Arc::new(doc! {
            "name": "supabase", "generatorType": "SUPABASE", "secretName": "SB_JWT_SECRET", "issuer": "https://p.example/auth/v1",
        });
        let now = chrono::Utc::now().timestamp();
        let claims =
            json!({ "sub": "u1", "role": "authenticated", "iss": "https://p.example/auth/v1", "exp": now + 3600 });
        let found = verify(&app, &user, "SUPABASE", &format!("Bearer {}", signed(&claims, SECRET)), &[&provider]).await;
        assert_eq!(role_of(&found.expect("checked")), Some("authenticated".to_owned()));
        // Signed with another secret, expired, of another issuer.
        let other =
            verify(&app, &user, "SUPABASE", &signed(&claims, "another-secret-of-enough-letters-x"), &[&provider]).await;
        assert!(other.is_err(), "{other:?}");
        let mut old = claims.clone();
        old["exp"] = json!(now - 10);
        let expired = verify(&app, &user, "SUPABASE", &signed(&old, SECRET), &[&provider]).await;
        assert!(format!("{expired:?}").contains("jwt expired"), "{expired:?}");
        let mut elsewhere = claims.clone();
        elsewhere["iss"] = json!("https://other.example/auth/v1");
        let refused = verify(&app, &user, "SUPABASE", &signed(&elsewhere, SECRET), &[&provider]).await;
        assert!(format!("{refused:?}").contains("issuer invalid"), "{refused:?}");
        // A provider which names no secret, or a secret which is not there.
        let nameless = Arc::new(doc! { "name": "supabase", "generatorType": "SUPABASE" });
        assert!(verify(&app, &user, "SUPABASE", &signed(&claims, SECRET), &[&nameless]).await.is_err());
        let missing = Arc::new(doc! { "name": "supabase", "generatorType": "SUPABASE", "secretName": "SB_NOT_THERE" });
        assert!(verify(&app, &user, "SUPABASE", &signed(&claims, SECRET), &[&missing]).await.is_err());
    }

    #[tokio::test]
    async fn the_project_of_the_server_checks_the_tokens_of_its_account() {
        let (app, _root) = crate::testing::app_with(&[]).await;
        let folder = tempfile::tempdir().unwrap();
        let own = folder.path().join("api_maker");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(
            own.join("config.toml"),
            "[project]\nname = \"p\"\n\n[db]\nurl = \"postgresql://u:p@127.0.0.1:1/p\"\n",
        )
        .unwrap();
        let context = Arc::new(crate::supabase::Context::of_folder(&own, &|_| None).unwrap());
        let account = ObjectId::new();
        context.set_account(account);
        app.supabase.set(Arc::clone(&context));
        let user = doc! { "_id": account, "apiPath": "admin" };
        let provider = Arc::new(doc! { "name": "supabase", "generatorType": "SUPABASE" });
        let now = chrono::Utc::now().timestamp();
        // The anon key, the publishable key, the secret key, and a user's JWT.
        let anon = verify(&app, &user, "SUPABASE", &context.keys.anon_key, &[&provider]).await.expect("checked");
        assert_eq!(role_of(&anon), Some("anon".to_owned()));
        if let Some(publishable) = context.keys.publishable.first() {
            let found = verify(&app, &user, "SUPABASE", publishable, &[&provider]).await.expect("checked");
            assert_eq!(role_of(&found), Some("anon".to_owned()));
        }
        let service =
            verify(&app, &user, "SUPABASE", &context.keys.service_role_key, &[&provider]).await.expect("checked");
        assert_eq!(role_of(&service), Some("service_role".to_owned()));
        let claims = json!({ "sub": "u9", "role": "authenticated", "exp": now + 600 });
        let token = signed(&claims, &context.keys.jwt_secret);
        let found = verify(&app, &user, "SUPABASE", &format!("Bearer {token}"), &[&provider]).await.expect("checked");
        assert_eq!(role_of(&found), Some("authenticated".to_owned()));
        assert!(verify(&app, &user, "SUPABASE", "not a token", &[&provider]).await.is_err());
        // Another account of the server does not take the project's tokens : it has no secret named either.
        let other = doc! { "_id": ObjectId::new(), "apiPath": "other" };
        assert!(verify(&app, &other, "SUPABASE", &format!("Bearer {token}"), &[&provider]).await.is_err());
    }
}
