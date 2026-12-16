//! The tokens of OAuth 2 a call is sent with (`auth: { type: 'oauth2', tokenUrl, clientId, clientSecret }`).
//!
//! The token is asked of the address the call names (`client_credentials`, unless the call names another grant),
//! from the place the call itself leaves from, and kept in this process until shortly before it ends : the calls
//! which follow with the same keys ask for none. A token the API refuses (401) is asked for anew, once.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use am_sandbox::There;
use am_value::js::value::{as_number, is_nullish, to_text};
use bson::{Bson, Document, doc};
use sha2::Digest as _;

use super::asked::{one_of, text_of};
use super::sent::{DEFAULT_TIMEOUT_MS, form_encoded};
use crate::error::{Outcome, Thrown};

/// A token is taken for ended this long before it ends : a request which leaves with it arrives with it.
const BEFORE_ITS_END: Duration = Duration::from_secs(30);
/// How long a token is kept which does not say how long it lasts.
const WHEN_NOT_SAID: Duration = Duration::from_secs(60);
/// The most tokens which are kept : the ones which ended are dropped first, then all of them.
const MOST_KEPT: usize = 512;

/// A token which is kept.
struct Kept {
    token: String,
    until: Instant,
}

static TOKENS: LazyLock<parking_lot::Mutex<HashMap<String, Kept>>> = LazyLock::new(parking_lot::Mutex::default);

/// What a call asks a token with.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Asked {
    token_url: String,
    client_id: String,
    client_secret: String,
    /// `grant_type` : `client_credentials` when the call names none.
    grant: String,
    scope: Option<String>,
    audience: Option<String>,
    /// The id and the secret of the client go in a header (`Authorization: Basic`), not in the form.
    in_header: bool,
    /// What else the form of the request holds (`auth.params`) : `username` and `password` of the password grant,
    /// a `refresh_token`, a `resource`.
    more: Vec<(String, String)>,
    /// The milliseconds the request may take : the ones of the call.
    timeout: Bson,
}

impl Asked {
    /// What the `auth` of a call asks a token with.
    ///
    /// # Errors
    ///
    /// A key which is missing or holds what it can not hold, as a bad request.
    pub(super) fn of(auth: &Document, timeout: Option<&Bson>) -> Outcome<Self> {
        let text = |name: &str| text_of(auth, name, &format!("auth.{name}"));
        let needed = |name: &str| -> Outcome<String> {
            text(name)?
                .filter(|text| !text.is_empty())
                .ok_or_else(|| wrong(&format!("Please provide auth.{name} as string.")))
        };
        let in_header = match text("credentialsIn")?.as_deref() {
            None | Some("body") => false,
            Some("header") => true,
            Some(_) => return Err(wrong(&one_of("auth.credentialsIn", &["body", "header"]))),
        };
        let more = match auth.get("params").filter(|params| !is_nullish(params)) {
            None => Vec::new(),
            Some(Bson::Document(params)) => params
                .iter()
                .filter(|(_, value)| !is_nullish(value))
                .map(|(name, value)| (name.clone(), to_text(value)))
                .collect(),
            Some(_) => return Err(wrong("Please provide auth.params as object.")),
        };
        Ok(Self {
            token_url: needed("tokenUrl")?,
            client_id: needed("clientId")?,
            client_secret: text("clientSecret")?.unwrap_or_default(),
            grant: text("grantType")?
                .filter(|grant| !grant.is_empty())
                .unwrap_or_else(|| "client_credentials".to_owned()),
            scope: text("scope")?.filter(|scope| !scope.is_empty()),
            audience: text("audience")?.filter(|audience| !audience.is_empty()),
            in_header,
            more,
            timeout: timeout.filter(|timeout| !is_nullish(timeout)).cloned().unwrap_or(Bson::Int64(DEFAULT_TIMEOUT_MS)),
        })
    }

    /// What a token is kept under : everything it was asked with, the secret among it, as a hash.
    fn key(&self) -> String {
        let mut hash = sha2::Sha256::new();
        let mut part = |text: &str| {
            hash.update(u64::try_from(text.len()).unwrap_or(u64::MAX).to_be_bytes());
            hash.update(text.as_bytes());
        };
        for text in [&self.token_url, &self.client_id, &self.client_secret, &self.grant] {
            part(text);
        }
        part(self.scope.as_deref().unwrap_or_default());
        part(self.audience.as_deref().unwrap_or_default());
        part(if self.in_header { "header" } else { "body" });
        for (name, value) in &self.more {
            part(name);
            part(value);
        }
        hex::encode(hash.finalize())
    }

    /// The request a token is asked with (RFC 6749, 4.4) : a form.
    fn request(&self) -> Document {
        let mut fields: Vec<(&str, &str)> = vec![("grant_type", &self.grant)];
        let mut headers = doc! { "content-type": "application/x-www-form-urlencoded", "accept": "application/json" };
        if self.in_header {
            let pair = format!("{}:{}", form_encoded(&self.client_id), form_encoded(&self.client_secret));
            headers.insert("authorization", format!("Basic {}", am_value::base64::encode(pair.as_bytes())));
        } else {
            fields.push(("client_id", &self.client_id));
            if !self.client_secret.is_empty() {
                fields.push(("client_secret", &self.client_secret));
            }
        }
        if let Some(scope) = &self.scope {
            fields.push(("scope", scope));
        }
        if let Some(audience) = &self.audience {
            fields.push(("audience", audience));
        }
        fields.extend(self.more.iter().map(|(name, value)| (name.as_str(), value.as_str())));
        let body: Vec<String> =
            fields.iter().map(|(name, value)| format!("{}={}", form_encoded(name), form_encoded(value))).collect();
        doc! {
            "method": "POST", "url": &self.token_url, "headers": headers, "body": body.join("&"),
            "timeout": self.timeout.clone(),
        }
    }
}

fn wrong(message: &str) -> Thrown {
    Thrown::validation(vec![message.to_owned()])
}

/// Forgets the token which is kept for a call : the API it was sent to refused it.
pub(super) fn forget(asked: &Asked) {
    TOKENS.lock().remove(&asked.key());
}

/// The token a call is sent with : the one which is kept, else a new one, asked from where the call leaves.
///
/// # Errors
///
/// What kept the request of the token from being answered, and an answer which holds no token.
pub(super) async fn token(there: &Arc<dyn There>, asked: &Asked) -> Outcome<String> {
    let key = asked.key();
    if let Some(kept) = TOKENS.lock().get(&key).filter(|kept| kept.until > Instant::now()) {
        return Ok(kept.token.clone());
    }
    let told = there.ask("http", Bson::Document(asked.request())).await.map_err(super::thrown_of)?;
    let Bson::Document(mut told) = told else { return Err(no_token(asked, 0, "")) };
    let status = super::status_of(&told);
    let text = match super::read::came(&mut told) {
        super::read::Came::Text(text) => text,
        super::read::Came::Bytes(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
    };
    let answer = am_value::json::parse(&text).ok();
    let answer = answer.as_ref().and_then(Bson::as_document);
    let token = answer.and_then(|answer| answer.get_str("access_token").ok()).filter(|token| !token.is_empty());
    let (true, Some(token)) = ((200..300).contains(&status), token) else { return Err(no_token(asked, status, &text)) };
    // `expires_in` : seconds, which some servers write as a text.
    let lasts = answer
        .and_then(|answer| answer.get("expires_in"))
        .and_then(|seconds| as_number(seconds).or_else(|| seconds.as_str().and_then(|text| text.trim().parse().ok())))
        .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
        .map_or(WHEN_NOT_SAID, |seconds| {
            Duration::from_secs_f64(seconds.min(86_400.0 * 365.0)).saturating_sub(BEFORE_ITS_END)
        });
    if !lasts.is_zero() {
        let mut tokens = TOKENS.lock();
        if tokens.len() >= MOST_KEPT {
            let now = Instant::now();
            tokens.retain(|_, kept| kept.until > now);
            if tokens.len() >= MOST_KEPT {
                tokens.clear();
            }
        }
        tokens.insert(key, Kept { token: token.to_owned(), until: Instant::now() + lasts });
    }
    Ok(token.to_owned())
}

/// The error of a request of a token which gave none : the status, and the start of what was answered.
fn no_token(asked: &Asked, status: i32, answered: &str) -> Thrown {
    let start: String = answered.chars().take(300).collect();
    Thrown::exception(format!(
        "The token of OAuth 2 could not be read from {} : it answered with the status {status}{}{start}",
        asked.token_url,
        if start.is_empty() { "." } else { " : " }
    ))
}

#[cfg(test)]
mod tests {
    use am_sandbox::Wrong;
    use bson::bson;
    use futures_util::future::BoxFuture;

    use super::*;

    /// A server of tokens : every request is kept, and answered with what the test says.
    #[derive(Debug)]
    struct Issuer {
        asked: parking_lot::Mutex<Vec<Document>>,
        answers: Bson,
        status: i32,
    }

    impl There for Issuer {
        fn runtime(&self) -> &str {
            "javascript"
        }

        fn ask<'a>(&'a self, what: &'a str, of: Bson) -> BoxFuture<'a, Result<Bson, Wrong>> {
            Box::pin(async move {
                assert_eq!(what, "http");
                let of = of.as_document().cloned().unwrap_or_default();
                let count = {
                    let mut asked = self.asked.lock();
                    asked.push(of.clone());
                    asked.len()
                };
                if of.get_str("url").unwrap_or_default().contains("//down") {
                    return Err(Wrong::said("connect ECONNREFUSED"));
                }
                let body = match &self.answers {
                    Bson::String(text) => text.clone(),
                    Bson::Document(answer) => {
                        let mut answer = answer.clone();
                        if answer.get_str("access_token").ok() == Some("counted") {
                            answer.insert("access_token", format!("token-{count}"));
                        }
                        am_value::json::to_string(&Bson::Document(answer))
                    }
                    other => am_value::json::to_string(other),
                };
                Ok(
                    bson!({ "statusCode": self.status, "headers": { "content-type": "application/json" }, "trailers": {}, "body": body }),
                )
            })
        }
    }

    fn issuer(answers: Bson, status: i32) -> (Arc<Issuer>, Arc<dyn There>) {
        let issuer = Arc::new(Issuer { asked: parking_lot::Mutex::default(), answers, status });
        let there: Arc<dyn There> = Arc::clone(&issuer) as Arc<dyn There>;
        (issuer, there)
    }

    /// Keys no other test asks a token with : the tokens are kept for the whole process.
    fn asked(name: &str, more: Document) -> Asked {
        let mut auth =
            doc! { "tokenUrl": format!("http://id.test/{name}/token"), "clientId": "app", "clientSecret": "s3cret" };
        auth.extend(more);
        Asked::of(&auth, None).expect("what a token is asked with")
    }

    #[tokio::test]
    async fn a_token_is_asked_for_with_a_form_and_kept_until_it_ends() {
        let (issuer, there) =
            issuer(bson!({ "access_token": "counted", "token_type": "Bearer", "expires_in": 3600 }), 200);
        let asked = asked("kept", doc! { "scope": "read write", "audience": "https://api.test" });
        assert_eq!(token(&there, &asked).await.expect("a token"), "token-1");
        assert_eq!(
            issuer.asked.lock()[0],
            doc! {
                "method": "POST", "url": "http://id.test/kept/token",
                "headers": { "content-type": "application/x-www-form-urlencoded", "accept": "application/json" },
                "body": "grant_type=client_credentials&client_id=app&client_secret=s3cret&scope=read+write&audience=https%3A%2F%2Fapi.test",
                "timeout": 600_000_i64,
            }
        );
        // The token is kept : nothing is asked.
        assert_eq!(token(&there, &asked).await.expect("a token"), "token-1");
        assert_eq!(issuer.asked.lock().len(), 1);
        // Another scope is another token.
        let other = super::tests::asked("kept", doc! { "scope": "read" });
        assert_eq!(token(&there, &other).await.expect("a token"), "token-2");
        // A token which is forgotten is asked for anew.
        forget(&asked);
        assert_eq!(token(&there, &asked).await.expect("a token"), "token-3");
        assert_eq!(token(&there, &other).await.expect("a token"), "token-2");
        assert_eq!(issuer.asked.lock().len(), 3);
    }

    #[tokio::test]
    async fn the_client_can_say_who_it_is_in_a_header_and_ask_with_another_grant() {
        let (issuer, there) = issuer(bson!({ "access_token": "t", "expires_in": "120" }), 201);
        let asked = asked(
            "header",
            doc! {
                "clientId": "my app", "clientSecret": "a:b", "credentialsIn": "header", "grantType": "password", "timeout": 5,
                "params": { "username": "ada", "password": "p w", "skipped": null, "count": 2 },
            },
        );
        let asked = Asked { timeout: bson!(1500), ..asked };
        assert_eq!(token(&there, &asked).await.expect("a token"), "t");
        let sent = issuer.asked.lock()[0].clone();
        assert_eq!(sent.get_str("body").ok(), Some("grant_type=password&username=ada&password=p+w&count=2"));
        // `my+app:a%3Ab` : the id and the secret as a form writes them, then as Base64 (RFC 6749, 2.3.1).
        assert_eq!(
            sent.get_document("headers").expect("headers").get_str("authorization").ok(),
            Some("Basic bXkrYXBwOmElM0Fi")
        );
        assert_eq!(sent.get("timeout"), Some(&bson!(1500)));
        // A client without a secret sends none.
        let (issuer, there) = super::tests::issuer(bson!({ "access_token": "public" }), 200);
        let public = Asked::of(
            &doc! { "tokenUrl": "http://id.test/public/token", "clientId": "app", "timeout": 900 },
            Some(&bson!(900)),
        )
        .expect("what a token is asked with");
        assert_eq!(token(&there, &public).await.expect("a token"), "public");
        assert_eq!(issuer.asked.lock()[0].get_str("body").ok(), Some("grant_type=client_credentials&client_id=app"));
        assert_eq!(issuer.asked.lock()[0].get("timeout"), Some(&bson!(900)));
    }

    #[tokio::test]
    async fn a_token_which_ends_at_once_is_not_kept() {
        let (issuer, there) = issuer(bson!({ "access_token": "counted", "expires_in": 20 }), 200);
        let asked = asked("short", doc! {});
        assert_eq!(token(&there, &asked).await.expect("a token"), "token-1");
        assert_eq!(token(&there, &asked).await.expect("a token"), "token-2");
        assert_eq!(issuer.asked.lock().len(), 2);
    }

    #[tokio::test]
    async fn an_answer_without_a_token_is_an_error_which_says_what_was_answered() {
        for (answers, status, expected) in [
            (
                bson!({ "error": "invalid_client" }),
                401,
                "The token of OAuth 2 could not be read from http://id.test/refused/token : it answered with the status 401 : {\"error\":\"invalid_client\"}",
            ),
            (
                bson!({ "access_token": "t" }),
                500,
                "The token of OAuth 2 could not be read from http://id.test/refused/token : it answered with the status 500 : {\"access_token\":\"t\"}",
            ),
            (
                bson!({ "access_token": "" }),
                200,
                "The token of OAuth 2 could not be read from http://id.test/refused/token : it answered with the status 200 : {\"access_token\":\"\"}",
            ),
            (
                bson!("<html>no</html>"),
                200,
                "The token of OAuth 2 could not be read from http://id.test/refused/token : it answered with the status 200 : <html>no</html>",
            ),
            (
                bson!(""),
                204,
                "The token of OAuth 2 could not be read from http://id.test/refused/token : it answered with the status 204.",
            ),
        ] {
            let (_, there) = issuer(answers, status);
            let Err(Thrown::Exception(exception)) = token(&there, &asked("refused", doc! {})).await else {
                panic!("no token")
            };
            assert_eq!(exception.message, expected);
        }
        // A server which is not there.
        let (_, there) = issuer(bson!({}), 200);
        let down = Asked::of(&doc! { "tokenUrl": "http://down/token", "clientId": "app" }, None).expect("asked");
        let Err(Thrown::Exception(exception)) = token(&there, &down).await else { panic!("no token") };
        assert_eq!(exception.message, "connect ECONNREFUSED");
    }

    #[test]
    fn what_a_token_is_asked_with_is_checked() {
        let message = |auth: Document| match Asked::of(&auth, None) {
            Err(Thrown::Errors(errors)) => errors[0].get_str("message").unwrap_or_default().to_owned(),
            other => panic!("errors, not {other:?}"),
        };
        assert_eq!(message(doc! { "clientId": "app" }), "Please provide auth.tokenUrl as string.");
        assert_eq!(message(doc! { "tokenUrl": "", "clientId": "app" }), "Please provide auth.tokenUrl as string.");
        assert_eq!(message(doc! { "tokenUrl": "http://id/token" }), "Please provide auth.clientId as string.");
        assert_eq!(
            message(doc! { "tokenUrl": "http://id/token", "clientId": {} }),
            "Please provide auth.clientId as string."
        );
        assert_eq!(
            message(doc! { "tokenUrl": "http://id/token", "clientId": "app", "credentialsIn": "query" }),
            "Invalid value for auth.credentialsIn. Allowed values are [body, header]."
        );
        assert_eq!(
            message(doc! { "tokenUrl": "http://id/token", "clientId": "app", "params": "a=1" }),
            "Please provide auth.params as object."
        );
        // Every key is part of what a token is kept under.
        let one = asked("keys", doc! {});
        for more in [
            doc! { "clientId": "other" },
            doc! { "clientSecret": "other" },
            doc! { "scope": "a" },
            doc! { "audience": "a" },
            doc! { "grantType": "password" },
            doc! { "credentialsIn": "header" },
            doc! { "params": { "a": "1" } },
        ] {
            assert_ne!(one.key(), asked("keys", more.clone()).key(), "{more}");
        }
        assert_eq!(one.key(), asked("keys", doc! {}).key());
        assert_eq!(one.key().len(), 64);
        // What is next to each other is not read as one : `ab` + `c` is not `a` + `bc`.
        assert_ne!(
            asked("keys", doc! { "scope": "ab", "audience": "c" }).key(),
            asked("keys", doc! { "scope": "a", "audience": "bc" }).key()
        );
    }
}
