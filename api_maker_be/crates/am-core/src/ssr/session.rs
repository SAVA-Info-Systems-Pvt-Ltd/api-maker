//! What a website keeps in the browser of a visitor, in cookies of its own.
//!
//! - **The session** (`am_s_<website>`) : the tokens of the visitor, by their kind (`db`, `google`...), and when the
//!   session ends. Sealed with AES-256-GCM (`am_crypto::v2`) under a key of the installation for this website alone :
//!   it can not be read nor changed in the browser, and a session of one website does not open on another.
//! - **The CSRF secret** (`am_c_<website>`) : random bytes. The token a form carries is a keyed hash of them
//!   ([`csrf_token`]) : a page of another site can neither read the cookie nor make the token.
//! - **The messages** of `ctx.flash` (`am_f_<website>`), sealed too, read once.
//! - **The preview** (`am_p_<website>`) : the panel opened the website for a person of its account ; errors show what
//!   failed and where, and nothing is kept in the cache of the pages.
//!
//! Every one is `HttpOnly` and `SameSite=Lax`, `Secure` over TLS, with the path of the website : under one host
//! the websites do not see each other's cookies. Behind a domain of its own, over TLS, the session is a `__Host-`
//! cookie.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The longest a cookie may be : what browsers keep.
const MOST: usize = 4_000;

/// The cookies of a request : `name=value; name=value`, by name. A value between quotes loses them ; the first value
/// of a name is its value.
#[must_use]
pub fn cookies_of(header: &str) -> BTreeMap<String, String> {
    let mut cookies = BTreeMap::new();
    for pair in header.split(';') {
        let Some((name, value)) = pair.split_once('=') else { continue };
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let value = value.trim();
        let value = value.strip_prefix('"').and_then(|inner| inner.strip_suffix('"')).unwrap_or(value);
        cookies.entry(name.to_owned()).or_insert_with(|| value.to_owned());
    }
    cookies
}

/// Where the cookies of a website go, for one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The name of the website.
    pub site: String,
    /// The path the cookies are for : the base path of the website (`/ssr/shop`), or `/` behind a domain.
    pub path: String,
    /// The request came over TLS : the cookies are `Secure`.
    pub secure: bool,
}

impl Place {
    /// The name of the session : `__Host-` over TLS at the root of a domain.
    #[must_use]
    pub fn session_name(&self) -> String {
        if self.secure && self.path == "/" {
            format!("__Host-am_s_{}", self.site)
        } else {
            format!("am_s_{}", self.site)
        }
    }

    /// The names the session can have been sent under.
    #[must_use]
    pub fn session_names(&self) -> [String; 2] {
        [format!("__Host-am_s_{}", self.site), format!("am_s_{}", self.site)]
    }

    /// The name of the cookie of the CSRF secret.
    #[must_use]
    pub fn csrf_name(&self) -> String {
        format!("am_c_{}", self.site)
    }

    /// The name of the cookie of the messages of `ctx.flash`.
    #[must_use]
    pub fn flash_name(&self) -> String {
        format!("am_f_{}", self.site)
    }

    /// The name of the cookie which changes when the code of the website dropped kept pages for its visitor : a browser
    /// keeps the page of a visitor for the cookies it was asked with (`vary: cookie`), so it asks again.
    #[must_use]
    pub fn dropped_name(&self) -> String {
        format!("am_d_{}", self.site)
    }

    /// The name of the cookie of the pass of the preview.
    #[must_use]
    pub fn preview_name(&self) -> String {
        format!("am_p_{}", self.site)
    }

    /// A cookie of the website (`Set-Cookie`), for `max_age` seconds, gone at once with 0, kept for the time of the
    /// browser with `None`.
    #[must_use]
    pub fn cookie(&self, name: &str, value: &str, max_age: Option<i64>) -> String {
        let mut cookie = format!("{name}={value}; Path={}; HttpOnly; SameSite=Lax", self.path);
        if self.secure {
            cookie.push_str("; Secure");
        }
        if let Some(seconds) = max_age {
            cookie.push_str(&format!("; Max-Age={}", seconds.max(0)));
        }
        cookie
    }
}

/// A cookie a page set (`ctx.cookies.set`), written as the browser takes it. The cookies of API Maker itself are not
/// set by a page ; `HttpOnly`, `SameSite=Lax` and `Secure` over TLS unless the page says otherwise.
///
/// # Errors
///
/// What makes it no cookie : its name, a value which would end it, a cookie too long.
pub fn page_cookie(place: &Place, cookie: &serde_json::Value) -> Result<String, String> {
    let text = |key: &str| cookie.get(key).and_then(serde_json::Value::as_str);
    let name = text("name").unwrap_or_default();
    let valid_name =
        !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte));
    if !valid_name {
        return Err(format!("`{name}` is no name of a cookie."));
    }
    if name.starts_with("am_") || name.starts_with("__Host-am_") || name.starts_with("__Secure-am_") {
        return Err(format!("`{name}` : the cookies whose names start with `am_` are reserved."));
    }
    let value = text("value").unwrap_or_default();
    if value.bytes().any(|byte| byte < 0x21 || byte == 0x7f || matches!(byte, b'"' | b',' | b';' | b'\\')) {
        return Err(format!(
            "The value of `{name}` has a character a cookie can not hold : encode it (encodeURIComponent)."
        ));
    }
    let path = text("path").map_or_else(|| place.path.clone(), str::to_owned);
    if path.bytes().any(|byte| byte < 0x20 || byte == b';') {
        return Err(format!("`{path}` is no path of a cookie."));
    }
    let flag = |key: &str, default: bool| cookie.get(key).and_then(serde_json::Value::as_bool).unwrap_or(default);
    let mut written = format!("{name}={value}; Path={path}");
    if flag("httpOnly", true) {
        written.push_str("; HttpOnly");
    }
    let same_site = match text("sameSite").map(str::to_ascii_lowercase).as_deref() {
        Some("strict") => "Strict",
        Some("none") => "None",
        _ => "Lax",
    };
    written.push_str(&format!("; SameSite={same_site}"));
    if flag("secure", place.secure) || same_site == "None" {
        written.push_str("; Secure");
    }
    if let Some(seconds) = cookie.get("maxAge").and_then(serde_json::Value::as_f64) {
        #[expect(clippy::cast_possible_truncation, reason = "seconds a browser keeps a cookie")]
        let seconds = seconds.clamp(0.0, 4.0e8) as i64;
        written.push_str(&format!("; Max-Age={seconds}"));
    } else if let Some(expires) = text("expires").and_then(am_value::js::date::parse) {
        written.push_str(&format!(
            "; Expires={}",
            httpdate::fmt_http_date(
                std::time::UNIX_EPOCH + std::time::Duration::from_millis(u64::try_from(expires).unwrap_or(0))
            )
        ));
    }
    if written.len() > MOST {
        return Err(format!("The cookie `{name}` is longer than a browser keeps."));
    }
    Ok(written)
}

/// The session of a visitor, as it is sealed in its cookie.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    /// The tokens, by their kind : `db`, `custom`, `aws`, `google`, `azure`.
    #[serde(rename = "t", default)]
    pub tokens: BTreeMap<String, String>,
    /// The refresh tokens, by their kind.
    #[serde(rename = "r", default, skip_serializing_if = "BTreeMap::is_empty")]
    pub refresh: BTreeMap<String, String>,
    /// When the session ends, in seconds since 1970.
    #[serde(rename = "e")]
    pub ends: i64,
}

/// What a session is sealed for : this website, this installation.
fn purpose(kind: &str, site_id: &str) -> String {
    format!("ssr {kind} {site_id}")
}

impl Session {
    /// The session sealed in a cookie, when it opens and has not ended.
    #[must_use]
    pub fn open(sealed: &str, secret: &str, site_id: &str, now: i64) -> Option<Self> {
        let plain = am_crypto::v2::open(sealed, secret, &purpose("session", site_id)).ok()?;
        let session: Self = serde_json::from_str(&plain).ok()?;
        (session.ends > now).then_some(session)
    }

    /// The session, sealed for its cookie.
    ///
    /// # Errors
    ///
    /// No random bytes, or a session longer than a cookie may be.
    pub fn seal(&self, secret: &str, site_id: &str) -> Result<String, String> {
        let plain = serde_json::to_string(self).map_err(|error| error.to_string())?;
        let sealed =
            am_crypto::v2::seal(&plain, secret, &purpose("session", site_id)).map_err(|error| error.to_string())?;
        if sealed.len() > MOST {
            return Err("The tokens of the visitor are longer than a cookie may be.".to_owned());
        }
        Ok(sealed)
    }
}

/// The CSRF token of a secret of the cookie of a visitor, for a website : a keyed hash which only this server makes.
#[must_use]
pub fn csrf_token(secret: &str, site_id: &str, cookie_secret: &str) -> String {
    let key = format!("am-ssr-csrf:{secret}");
    let hashed = am_crypto::hash::hmac_sha256_hex(key.as_bytes(), format!("{site_id}:{cookie_secret}").as_bytes());
    hashed[..40.min(hashed.len())].to_owned()
}

/// Whether a token a request carries is the token of the secret of its cookie.
#[must_use]
pub fn csrf_matches(secret: &str, site_id: &str, cookie_secret: &str, sent: &str) -> bool {
    !cookie_secret.is_empty()
        && !sent.is_empty()
        && am_crypto::hash::same_secret(csrf_token(secret, site_id, cookie_secret).as_bytes(), sent.as_bytes())
}

/// A new secret for the CSRF cookie : 16 random bytes, as hexadecimal digits.
#[must_use]
pub fn new_secret() -> String {
    let mut bytes = [0_u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        // Without random bytes of the system : the clock and an id, which nobody else guesses either.
        return am_crypto::hash::sha256_hex(
            format!("{:?}{}", std::time::SystemTime::now(), uuid::Uuid::new_v4()).as_bytes(),
        )[..32]
            .to_owned();
    }
    hex::encode(bytes)
}

/// A nonce for the CSP of one answer.
#[must_use]
pub fn nonce() -> String {
    let mut bytes = [0_u8; 18];
    if getrandom::fill(&mut bytes).is_err() {
        return uuid::Uuid::new_v4().simple().to_string();
    }
    am_value::base64::encode(&bytes)
}

/// The messages of `ctx.flash`, sealed for their cookie.
///
/// # Errors
///
/// No random bytes, or messages longer than a cookie may be.
pub fn seal_flash(messages: &[serde_json::Value], secret: &str, site_id: &str) -> Result<String, String> {
    let plain = serde_json::to_string(messages).map_err(|error| error.to_string())?;
    let sealed = am_crypto::v2::seal(&plain, secret, &purpose("flash", site_id)).map_err(|error| error.to_string())?;
    if sealed.len() > MOST {
        return Err("The messages of ctx.flash are longer than a cookie may be.".to_owned());
    }
    Ok(sealed)
}

/// The messages of `ctx.flash` a cookie holds : nothing for a cookie which does not open.
#[must_use]
pub fn open_flash(sealed: &str, secret: &str, site_id: &str) -> Vec<serde_json::Value> {
    am_crypto::v2::open(sealed, secret, &purpose("flash", site_id))
        .ok()
        .and_then(|plain| serde_json::from_str::<Vec<serde_json::Value>>(&plain).ok())
        .unwrap_or_default()
}

/// The pass of the preview : the person of the panel it was made for, and when it ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preview {
    /// The account of the website.
    #[serde(rename = "a")]
    pub account: String,
    /// When the pass ends, in seconds since 1970.
    #[serde(rename = "e")]
    pub ends: i64,
}

impl Preview {
    /// The pass, sealed for its cookie and the address the panel opens.
    ///
    /// # Errors
    ///
    /// No random bytes.
    pub fn seal(&self, secret: &str, site_id: &str) -> Result<String, String> {
        let plain = serde_json::to_string(self).map_err(|error| error.to_string())?;
        am_crypto::v2::seal(&plain, secret, &purpose("preview", site_id)).map_err(|error| error.to_string())
    }

    /// The pass a cookie holds, when it opens and has not ended.
    #[must_use]
    pub fn open(sealed: &str, secret: &str, site_id: &str, now: i64) -> Option<Self> {
        let plain = am_crypto::v2::open(sealed, secret, &purpose("preview", site_id)).ok()?;
        let preview: Self = serde_json::from_str(&plain).ok()?;
        (preview.ends > now).then_some(preview)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SECRET: &str = "the secret of the installation";

    fn place(secure: bool, path: &str) -> Place {
        Place { site: "shop".to_owned(), path: path.to_owned(), secure }
    }

    #[test]
    fn the_cookies_of_a_request_are_read_by_name() {
        let cookies = cookies_of("a=1; b=\"two\";  c = three ;bad; =x; a=again");
        assert_eq!(cookies.get("a").map(String::as_str), Some("1"));
        assert_eq!(cookies.get("b").map(String::as_str), Some("two"));
        assert_eq!(cookies.get("c").map(String::as_str), Some("three"));
        assert_eq!(cookies.len(), 3);
    }

    #[test]
    fn the_cookies_of_a_website_are_its_own() {
        let direct = place(false, "/ssr/shop");
        assert_eq!(
            direct.cookie("am_s_shop", "v2:x", Some(60)),
            "am_s_shop=v2:x; Path=/ssr/shop; HttpOnly; SameSite=Lax; Max-Age=60"
        );
        assert_eq!(direct.session_name(), "am_s_shop");
        let domain = place(true, "/");
        assert_eq!(domain.session_name(), "__Host-am_s_shop");
        assert!(domain.cookie("x", "y", None).ends_with("; Secure"));
        assert_eq!(domain.cookie("x", "", Some(-5)), "x=; Path=/; HttpOnly; SameSite=Lax; Secure; Max-Age=0");
    }

    #[test]
    fn a_session_opens_on_its_own_website_only_and_until_it_ends() {
        let session = Session {
            tokens: BTreeMap::from([("db".to_owned(), "token".to_owned())]),
            refresh: BTreeMap::new(),
            ends: 2_000,
        };
        let sealed = session.seal(SECRET, "site-1").expect("sealed");
        assert!(sealed.starts_with("v2:"));
        assert!(!sealed.contains("token"));
        assert_eq!(Session::open(&sealed, SECRET, "site-1", 1_000), Some(session));
        assert_eq!(Session::open(&sealed, SECRET, "site-2", 1_000), None, "another website");
        assert_eq!(Session::open(&sealed, "another secret", "site-1", 1_000), None, "another installation");
        assert_eq!(Session::open(&sealed, SECRET, "site-1", 3_000), None, "ended");
        let mut changed = sealed.clone();
        changed.pop();
        changed.push(if sealed.ends_with('A') { 'B' } else { 'A' });
        assert_eq!(Session::open(&changed, SECRET, "site-1", 1_000), None, "changed in the browser");
        assert_eq!(Session::open("v2:garbage", SECRET, "site-1", 1_000), None);
    }

    #[test]
    fn a_csrf_token_is_made_by_this_server_for_this_website() {
        let token = csrf_token(SECRET, "site-1", "cookie-secret");
        assert_eq!(token.len(), 40);
        assert!(csrf_matches(SECRET, "site-1", "cookie-secret", &token));
        assert!(!csrf_matches(SECRET, "site-2", "cookie-secret", &token));
        assert!(!csrf_matches(SECRET, "site-1", "another", &token));
        assert!(!csrf_matches(SECRET, "site-1", "", &csrf_token(SECRET, "site-1", "")));
        assert!(!csrf_matches(SECRET, "site-1", "cookie-secret", ""));
        assert_ne!(new_secret(), new_secret());
        assert_eq!(new_secret().len(), 32);
    }

    #[test]
    fn messages_and_previews_are_sealed_too() {
        let messages = vec![json!({ "type": "success", "text": "Saved" })];
        let sealed = seal_flash(&messages, SECRET, "s").expect("sealed");
        assert_eq!(open_flash(&sealed, SECRET, "s"), messages);
        assert!(open_flash(&sealed, SECRET, "other").is_empty());
        assert!(open_flash("plain text", SECRET, "s").is_empty());
        let preview = Preview { account: "a1".to_owned(), ends: 100 };
        let sealed = preview.seal(SECRET, "s").expect("sealed");
        assert_eq!(Preview::open(&sealed, SECRET, "s", 50), Some(preview));
        assert_eq!(Preview::open(&sealed, SECRET, "s", 150), None);
        let session = Session { ends: 100, ..Session::default() }.seal(SECRET, "s").expect("sealed");
        assert_eq!(Preview::open(&session, SECRET, "s", 50), None, "a session is no preview");
    }

    #[test]
    fn a_cookie_of_a_page_is_safe_by_default_and_never_one_of_api_maker() {
        let place = place(true, "/ssr/shop");
        assert_eq!(
            page_cookie(&place, &json!({ "name": "theme", "value": "dark", "maxAge": 3600 })).expect("a cookie"),
            "theme=dark; Path=/ssr/shop; HttpOnly; SameSite=Lax; Secure; Max-Age=3600"
        );
        assert_eq!(
            page_cookie(
                &place,
                &json!({ "name": "seen", "value": "1", "httpOnly": false, "sameSite": "strict", "path": "/" })
            )
            .expect("a cookie"),
            "seen=1; Path=/; SameSite=Strict; Secure"
        );
        for (cookie, said) in [
            (json!({ "name": "am_s_shop", "value": "x" }), "are reserved"),
            (json!({ "name": "a b", "value": "x" }), "no name"),
            (json!({ "name": "a", "value": "x; Domain=evil" }), "can not hold"),
            (json!({ "name": "a", "value": "x".repeat(5000) }), "longer"),
        ] {
            let error = page_cookie(&place, &cookie).expect_err(&cookie.to_string());
            assert!(error.contains(said), "{cookie} : {error}");
        }
    }
}
