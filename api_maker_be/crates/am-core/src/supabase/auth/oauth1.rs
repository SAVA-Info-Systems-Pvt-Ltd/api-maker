//! OAuth 1.0a, which Twitter alone still speaks : each request is signed with the secret of the client (HMAC-SHA1) and says so
//! in its header, no code is exchanged. A token is asked for first ; the browser takes it to the sign-in page and brings
//! it back with a verifier ; both are exchanged for the tokens of the user (RFC 5849).

use std::collections::BTreeMap;
use std::time::Duration;

use super::Provider;

/// How long a request may take.
const PATIENCE: Duration = Duration::from_secs(10);
/// The most bytes of an answer.
const MOST_BYTES: usize = 1024 * 1024;

/// A token and its secret.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Token {
    /// `oauth_token`.
    pub token: String,
    /// `oauth_token_secret`.
    pub secret: String,
}

/// A text as OAuth 1.0a writes one (RFC 3986) : letters, digits and `-._~` stay.
fn escape(text: &str) -> String {
    super::external::go_escape(text).replace('+', "%20")
}

/// The signature of a request : its method, its address without the query, and every parameter in order.
fn signature(method: &str, address: &str, parameters: &BTreeMap<String, String>, secrets: (&str, &str)) -> String {
    use base64::Engine as _;
    use hmac::{KeyInit as _, Mac as _};
    let mut pairs: Vec<(String, String)> =
        parameters.iter().map(|(name, value)| (escape(name), escape(value))).collect();
    pairs.sort();
    let pairs: Vec<String> = pairs.into_iter().map(|(name, value)| format!("{name}={value}")).collect();
    let signed = format!("{method}&{}&{}", escape(address), escape(&pairs.join("&")));
    let key = format!("{}&{}", escape(secrets.0), escape(secrets.1));
    // (A key of any length is one.)
    let Ok(mut mac) = hmac::Hmac::<sha1::Sha1>::new_from_slice(key.as_bytes()) else { return String::new() };
    mac.update(signed.as_bytes());
    base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes())
}

/// Sends a signed `GET`. `own` : the parameters of OAuth, which go into the header ; `query` : the ones of the address.
async fn get(
    provider: &Provider,
    address: &str,
    own: &[(&str, &str)],
    query: &[(&str, &str)],
    secret: &str,
) -> Result<Vec<u8>, String> {
    let mut random = [0_u8; 8];
    getrandom::fill(&mut random).map_err(|error| format!("no random bytes : {error}"))?;
    let nonce = (u64::from_be_bytes(random) >> 1).to_string();
    let time = chrono::Utc::now().timestamp().to_string();
    let mut said: BTreeMap<String, String> = [
        ("oauth_consumer_key", provider.client()),
        ("oauth_nonce", &nonce),
        ("oauth_signature_method", "HMAC-SHA1"),
        ("oauth_timestamp", &time),
        ("oauth_version", "1.0"),
    ]
    .into_iter()
    .chain(own.iter().copied())
    .map(|(name, value)| (name.to_owned(), value.to_owned()))
    .collect();
    let mut all = said.clone();
    all.extend(query.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())));
    said.insert("oauth_signature".to_owned(), signature("GET", address, &all, (&provider.secret, secret)));
    let said: Vec<String> = said.iter().map(|(name, value)| format!("{name}=\"{}\"", escape(value))).collect();
    let query: Vec<String> = query.iter().map(|(name, value)| format!("{name}={}", escape(value))).collect();
    let asked = crate::fetch::Asked {
        method: "GET".to_owned(),
        url: if query.is_empty() { address.to_owned() } else { format!("{address}?{}", query.join("&")) },
        headers: vec![
            ("authorization".to_owned(), format!("OAuth {}", said.join(","))),
            ("user-agent".to_owned(), "api-maker".to_owned()),
        ],
        body: Vec::new(),
    };
    let answered = crate::fetch::once(asked, PATIENCE, MOST_BYTES).await.map_err(|error| error.to_string())?;
    if !(200..300).contains(&answered.status) {
        return Err(format!("{address} answered {}", answered.status));
    }
    Ok(answered.body)
}

/// The token of an answer, a form.
fn token_of(body: &[u8]) -> Result<Token, String> {
    let pairs: BTreeMap<String, String> = url::form_urlencoded::parse(body).into_owned().collect();
    let text = |name: &str| pairs.get(name).cloned().ok_or_else(|| format!("missing {name}"));
    Ok(Token { token: text("oauth_token")?, secret: text("oauth_token_secret")? })
}

/// Asks for the token a browser takes to the sign-in page, which sends it back to `callback`.
///
/// # Errors
///
/// What the provider answered instead.
pub async fn request_token(provider: &Provider, base: &str, callback: &str) -> Result<Token, String> {
    let address = format!("{base}/oauth/request_token");
    token_of(&get(provider, &address, &[("oauth_callback", callback)], &[], "").await?)
}

/// The tokens of the user, for the token and the verifier the browser came back with.
///
/// # Errors
///
/// What the provider answered instead.
pub async fn access_token(provider: &Provider, base: &str, token: &str, verifier: &str) -> Result<Token, String> {
    let address = format!("{base}/oauth/access_token");
    token_of(&get(provider, &address, &[("oauth_token", token), ("oauth_verifier", verifier)], &[], "").await?)
}

/// Reads an address for the user of a token.
///
/// # Errors
///
/// What the provider answered instead.
pub async fn read(
    provider: &Provider,
    address: &str,
    query: &[(&str, &str)],
    token: &Token,
) -> Result<serde_json::Value, String> {
    let body = get(provider, address, &[("oauth_token", &token.token)], query, &token.secret).await?;
    serde_json::from_slice(&body).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_signed_as_the_rfc_signs_its_own() {
        // The example of Twitter's own documentation ("Creating a signature").
        let parameters: BTreeMap<String, String> = [
            ("status", "Hello Ladies + Gentlemen, a signed OAuth request!"),
            ("include_entities", "true"),
            ("oauth_consumer_key", "xvz1evFS4wEEPTGEFPHBog"),
            ("oauth_nonce", "kYjzVBB8Y0ZFabxSWbWovY3uYSQ2pTgmZeNu2VS4cg"),
            ("oauth_signature_method", "HMAC-SHA1"),
            ("oauth_timestamp", "1318622958"),
            ("oauth_token", "370773112-GmHxMAgYyLbNEtIKZeRNFsMKPR9EyMZeS9weJAEb"),
            ("oauth_version", "1.0"),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect();
        let secrets = ("kAcSOqF21Fu85e7zjz7ZN2U4ZRhfV3WpwPAoE3Z7kBw", "LswwdoUaIvS8ltyTt5jkRh4J50vUPVVHtR2YPi5kE");
        let signed = signature("POST", "https://api.twitter.com/1.1/statuses/update.json", &parameters, secrets);
        assert_eq!(signed, "hCtSmYh+iHYCEqBWrE7C7hYmtUk=");
    }

    #[test]
    fn a_token_needs_its_secret() {
        let whole = token_of(b"oauth_token=a%20b&oauth_token_secret=c&oauth_callback_confirmed=true").unwrap();
        assert_eq!(whole, Token { token: "a b".to_owned(), secret: "c".to_owned() });
        assert!(token_of(b"oauth_token=a").is_err());
        assert!(token_of(b"{}").is_err());
    }
}
