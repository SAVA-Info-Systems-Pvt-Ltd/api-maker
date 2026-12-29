//! Signature Version 4 of AWS, as S3 and the stores which speak its language check it : a request signed in its
//! headers (`Authorization`), or an address which carries its signature (a link to download a file, good for a
//! time).
//!
//! The steps are the ones AWS describes (« Signature Version 4 signing process ») : the canonical request (the
//! method, the path, the query, the headers signed and the SHA-256 of the body), the text to sign (the time, the
//! scope `<date>/<region>/s3/aws4_request`, the SHA-256 of the canonical request), and the key of the day, region and
//! service (HMAC-SHA256 four times from `AWS4<secret>`).
//!
//! The same signature serves the other services of AWS ([`headers_for`]).

use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::{Digest as _, Sha256};

/// The algorithm, as it is written.
pub const ALGORITHM: &str = "AWS4-HMAC-SHA256";
/// The SHA-256 of nothing : the body of a request without one.
pub const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
/// What a link says of a body it does not sign.
pub const UNSIGNED: &str = "UNSIGNED-PAYLOAD";
/// The service.
const SERVICE: &str = "s3";

/// The keys a request is signed with.
#[derive(Clone, PartialEq, Eq)]
pub struct Keys {
    /// The access key (`AKIA…`).
    pub access_key: String,
    /// The secret key.
    pub secret_key: String,
    /// The token of a session, for keys which are lent for a time.
    pub session_token: Option<String>,
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Keys").field("access_key", &self.access_key).finish_non_exhaustive()
    }
}

/// The SHA-256 of bytes, in hex.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// HMAC-SHA256 of `data` under `key`.
fn hmac(key: &[u8], data: &[u8]) -> Vec<u8> {
    // HMAC takes a key of any length : the error is never given.
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(key) else { return Vec::new() };
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

/// A text as AWS encodes the parts of a path and of a query (`UriEncode`) : the letters, the digits and `-_.~` as
/// they are, every other byte `%XX` in capitals ; `/` too unless `keep_slash`.
#[must_use]
pub fn uri_encode(text: &str, keep_slash: bool) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') || (keep_slash && byte == b'/') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The query of a request as it is signed and sent : its pairs sorted, each name and value encoded.
#[must_use]
pub fn canonical_query(pairs: &[(String, String)]) -> String {
    let mut encoded: Vec<(String, String)> =
        pairs.iter().map(|(name, value)| (uri_encode(name, false), uri_encode(value, false))).collect();
    encoded.sort();
    encoded.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join("&")
}

/// A time as the signature writes it : `20130524T000000Z`, and its day `20130524`.
#[must_use]
pub fn stamps(millis: i64) -> (String, String) {
    let moment = chrono::DateTime::from_timestamp_millis(millis).unwrap_or_default();
    (moment.format("%Y%m%dT%H%M%SZ").to_string(), moment.format("%Y%m%d").to_string())
}

/// What is signed of a request.
#[derive(Debug, Clone)]
pub struct Request<'a> {
    /// `GET`, `PUT`…
    pub method: &'a str,
    /// The path, encoded as it is sent (`/bucket/a%20b.zip`).
    pub path: &'a str,
    /// The pairs of the query, as they are (not encoded).
    pub query: &'a [(String, String)],
    /// The headers which are signed, besides the ones the signature adds : names in small letters.
    pub headers: &'a [(String, String)],
    /// The SHA-256 of the body in hex, or [`UNSIGNED`].
    pub payload: &'a str,
}

/// The canonical request and the headers it signed (`host;x-amz-date`), from headers which hold every one signed.
fn canonical(request: &Request<'_>, headers: &[(String, String)]) -> (String, String) {
    let mut sorted: Vec<(String, String)> = headers
        .iter()
        .map(|(name, value)| (name.to_ascii_lowercase(), value.split_whitespace().collect::<Vec<_>>().join(" ")))
        .collect();
    sorted.sort();
    let lines: String = sorted.iter().map(|(name, value)| format!("{name}:{value}\n")).collect();
    let signed = sorted.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(";");
    let text = format!(
        "{}\n{}\n{}\n{lines}\n{signed}\n{}",
        request.method,
        request.path,
        canonical_query(request.query),
        request.payload
    );
    (text, signed)
}

/// The signature of a canonical request, for a service of AWS : what a server which checks a signature computes too
/// ([`crate::supabase::s3`]).
pub(crate) fn signature(
    keys: &Keys,
    region: &str,
    service: &str,
    amz_date: &str,
    day: &str,
    canonical: &str,
) -> String {
    let scope = format!("{day}/{region}/{service}/aws4_request");
    let to_sign = format!("{ALGORITHM}\n{amz_date}\n{scope}\n{}", sha256_hex(canonical.as_bytes()));
    signed(&key_of(&keys.secret_key, day, region, service), &to_sign)
}

/// The key a secret signs with on a day, in a region, for a service.
pub(crate) fn key_of(secret: &str, day: &str, region: &str, service: &str) -> Vec<u8> {
    let day = hmac(format!("AWS4{secret}").as_bytes(), day.as_bytes());
    [region, service, "aws4_request"].iter().fold(day, |key, part| hmac(&key, part.as_bytes()))
}

/// A text signed with a key of [`key_of`], in hex.
pub(crate) fn signed(key: &[u8], text: &str) -> String {
    hex::encode(hmac(key, text.as_bytes()))
}

/// Signs a request to S3 in its headers : gives the headers to send besides the ones of the request (`x-amz-date`,
/// `x-amz-content-sha256`, the token of a session, `authorization`). `host` is the host the request goes to, with
/// its port when it is not the one of its scheme.
#[must_use]
pub fn headers(keys: &Keys, region: &str, host: &str, request: &Request<'_>, millis: i64) -> Vec<(String, String)> {
    headers_for(keys, region, SERVICE, host, request, millis)
}

/// Signs a request to a service of AWS (`s3`, `sts`…) in its headers, as [`headers`] does for S3. Only S3
/// is sent the SHA-256 of the body in `x-amz-content-sha256` : the other services sign it in the canonical request
/// alone, as the SDKs of AWS do.
#[must_use]
pub fn headers_for(
    keys: &Keys,
    region: &str,
    service: &str,
    host: &str,
    request: &Request<'_>,
    millis: i64,
) -> Vec<(String, String)> {
    let (amz_date, day) = stamps(millis);
    let mut added = Vec::with_capacity(4);
    if service == SERVICE {
        added.push(("x-amz-content-sha256".to_owned(), request.payload.to_owned()));
    }
    added.push(("x-amz-date".to_owned(), amz_date.clone()));
    if let Some(token) = keys.session_token.as_ref().filter(|token| !token.is_empty()) {
        added.push(("x-amz-security-token".to_owned(), token.clone()));
    }
    let mut signed: Vec<(String, String)> = vec![("host".to_owned(), host.to_owned())];
    signed.extend(request.headers.iter().cloned());
    signed.extend(added.iter().cloned());
    let (text, names) = canonical(request, &signed);
    let signature = signature(keys, region, service, &amz_date, &day, &text);
    added.push((
        "authorization".to_owned(),
        format!(
            "{ALGORITHM} Credential={}/{day}/{region}/{service}/aws4_request, SignedHeaders={names}, Signature={signature}",
            keys.access_key
        ),
    ));
    added
}

/// A link which signs itself.
#[derive(Debug, Clone)]
pub struct Link<'a> {
    /// `GET`, most often.
    pub method: &'a str,
    /// The path, encoded as it is sent.
    pub path: &'a str,
    /// The pairs of the request (a `response-content-disposition`…), as they are.
    pub pairs: &'a [(String, String)],
    /// How long it is good for, at most a week.
    pub seconds: u64,
}

/// The query of a link which signs itself (`X-Amz-Signature`), good from `millis` : the pairs of the request and the
/// ones of the signature.
#[must_use]
pub fn presigned_query(keys: &Keys, region: &str, host: &str, link: &Link<'_>, millis: i64) -> String {
    let (amz_date, day) = stamps(millis);
    let (method, path, seconds) = (link.method, link.path, link.seconds);
    let mut query: Vec<(String, String)> = link.pairs.to_vec();
    query.push(("X-Amz-Algorithm".to_owned(), ALGORITHM.to_owned()));
    query.push(("X-Amz-Credential".to_owned(), format!("{}/{day}/{region}/{SERVICE}/aws4_request", keys.access_key)));
    query.push(("X-Amz-Date".to_owned(), amz_date.clone()));
    query.push(("X-Amz-Expires".to_owned(), seconds.clamp(1, 604_800).to_string()));
    if let Some(token) = keys.session_token.as_ref().filter(|token| !token.is_empty()) {
        query.push(("X-Amz-Security-Token".to_owned(), token.clone()));
    }
    query.push(("X-Amz-SignedHeaders".to_owned(), "host".to_owned()));
    let request = Request { method, path, query: &query, headers: &[], payload: UNSIGNED };
    let (text, _) = canonical(&request, &[("host".to_owned(), host.to_owned())]);
    let signature = signature(keys, region, SERVICE, &amz_date, &day, &text);
    // The signature last, as AWS writes its links : the order of a query is not signed.
    format!("{}&X-Amz-Signature={signature}", canonical_query(&query))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys and the moment of the examples of AWS (« Examples of how to calculate the signature »).
    fn example() -> (Keys, i64) {
        let keys = Keys {
            access_key: "AKIAIOSFODNN7EXAMPLE".to_owned(),
            secret_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".to_owned(),
            session_token: None,
        };
        (keys, 1_369_353_600_000)
    }

    fn signature_of(added: &[(String, String)]) -> String {
        let authorization = added.iter().find(|(name, _)| name == "authorization").map(|(_, value)| value.clone());
        authorization.and_then(|value| value.split("Signature=").nth(1).map(str::to_owned)).unwrap_or_default()
    }

    #[test]
    fn the_examples_of_aws_are_signed_as_aws_signs_them() {
        let (keys, at) = example();
        let host = "examplebucket.s3.amazonaws.com";
        // GET an object, a range of it.
        let range = [("range".to_owned(), "bytes=0-9".to_owned())];
        let request = Request { method: "GET", path: "/test.txt", query: &[], headers: &range, payload: EMPTY_SHA256 };
        let added = headers(&keys, "us-east-1", host, &request, at);
        assert_eq!(signature_of(&added), "f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41");
        let authorization = added.iter().find(|(name, _)| name == "authorization").map(|(_, value)| value.as_str());
        assert!(
            authorization.is_some_and(|value| value.starts_with(
                "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request, SignedHeaders=host;range;x-amz-content-sha256;x-amz-date,"
            )),
            "{authorization:?}"
        );
        // PUT an object, with a storage class and a date.
        let body = sha256_hex(b"Welcome to Amazon S3.");
        let put = [
            ("date".to_owned(), "Fri, 24 May 2013 00:00:00 GMT".to_owned()),
            ("x-amz-storage-class".to_owned(), "REDUCED_REDUNDANCY".to_owned()),
        ];
        let path = format!("/{}", uri_encode("test$file.text", true));
        let request = Request { method: "PUT", path: &path, query: &[], headers: &put, payload: &body };
        assert_eq!(
            signature_of(&headers(&keys, "us-east-1", host, &request, at)),
            "98ad721746da40c64f1a55b78f14c238d841ea1380cd77a1b5971af0ece108bd"
        );
        // The lifecycle of a bucket : a name without a value in the query.
        let query = [("lifecycle".to_owned(), String::new())];
        let request = Request { method: "GET", path: "/", query: &query, headers: &[], payload: EMPTY_SHA256 };
        assert_eq!(
            signature_of(&headers(&keys, "us-east-1", host, &request, at)),
            "fea454ca298b7da1c68078a5d1bdbfbbe0d65c699e0f91ac7a200a0136783543"
        );
        // A list of the objects of a bucket.
        let query = [("max-keys".to_owned(), "2".to_owned()), ("prefix".to_owned(), "J".to_owned())];
        let request = Request { method: "GET", path: "/", query: &query, headers: &[], payload: EMPTY_SHA256 };
        assert_eq!(
            signature_of(&headers(&keys, "us-east-1", host, &request, at)),
            "34b48302e7b5fa45bde8084f4b7868a86f0a534bc59db6670ed5711ef69dc6f7"
        );
    }

    /// The other services : the examples `get-vanilla` and `post-vanilla` of the test suite of Signature Version 4 of
    /// AWS (service `service`, 30 August 2015 12:36:00 UTC), and no `x-amz-content-sha256`.
    #[test]
    fn the_other_services_are_signed_as_the_test_suite_of_aws_signs_them() {
        let keys = Keys {
            access_key: "AKIDEXAMPLE".to_owned(),
            secret_key: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY".to_owned(),
            session_token: None,
        };
        let at = 1_440_938_160_000;
        for (method, expected) in [
            ("GET", "5fa00fa31553b73ebf1942676e86291e8372ff2a2260956d9b8aae1d763fbf31"),
            ("POST", "5da7c1a2acd57cee7505fc6676e4e544621c30862966e37dddb68e92efbe5d6b"),
        ] {
            let request = Request { method, path: "/", query: &[], headers: &[], payload: EMPTY_SHA256 };
            let added = headers_for(&keys, "us-east-1", "service", "example.amazonaws.com", &request, at);
            assert_eq!(signature_of(&added), expected, "{method}");
            let authorization = added.iter().find(|(name, _)| name == "authorization").map(|(_, value)| value.as_str());
            assert_eq!(
                authorization.map(|value| value.split(", Signature=").next().unwrap_or_default()),
                Some(
                    "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-1/service/aws4_request, SignedHeaders=host;x-amz-date"
                )
            );
            assert!(added.iter().all(|(name, _)| name != "x-amz-content-sha256"), "S3 only");
        }
        // The token of a session is sent and signed.
        let lent = Keys { session_token: Some("TOKEN".to_owned()), ..keys };
        let request = Request { method: "POST", path: "/", query: &[], headers: &[], payload: EMPTY_SHA256 };
        let added = headers_for(&lent, "ap-south-1", "sts", "sts.ap-south-1.amazonaws.com", &request, at);
        assert!(added.contains(&("x-amz-security-token".to_owned(), "TOKEN".to_owned())));
        let authorization = added.iter().find(|(name, _)| name == "authorization").map(|(_, value)| value.clone());
        assert!(
            authorization.is_some_and(|value| value
                .contains("/ap-south-1/sts/aws4_request, SignedHeaders=host;x-amz-date;x-amz-security-token,")),
            "{added:?}"
        );
    }

    #[test]
    fn a_link_signs_itself_as_aws_signs_it() {
        let (keys, at) = example();
        let link = Link { method: "GET", path: "/test.txt", pairs: &[], seconds: 86_400 };
        let query = presigned_query(&keys, "us-east-1", "examplebucket.s3.amazonaws.com", &link, at);
        assert!(
            query.contains("X-Amz-Credential=AKIAIOSFODNN7EXAMPLE%2F20130524%2Fus-east-1%2Fs3%2Faws4_request"),
            "{query}"
        );
        assert!(
            query.ends_with("X-Amz-Signature=aeeed9bbccd4d02ee5c0109b86d86835f995330da4c265957d157751f604d404"),
            "{query}"
        );
    }

    #[test]
    fn texts_are_encoded_as_aws_encodes_them() {
        assert_eq!(uri_encode("a b/c~d*", true), "a%20b/c~d%2A");
        assert_eq!(uri_encode("a b/c", false), "a%20b%2Fc");
        assert_eq!(uri_encode("é", true), "%C3%A9");
        let pairs = [("prefix".to_owned(), "a/b c".to_owned()), ("list-type".to_owned(), "2".to_owned())];
        assert_eq!(canonical_query(&pairs), "list-type=2&prefix=a%2Fb%20c");
        assert_eq!(stamps(1_369_353_600_000), ("20130524T000000Z".to_owned(), "20130524".to_owned()));
        assert_eq!(sha256_hex(b""), EMPTY_SHA256);
    }
}
