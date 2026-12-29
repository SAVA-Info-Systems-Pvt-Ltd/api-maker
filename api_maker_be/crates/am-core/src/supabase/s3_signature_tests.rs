//! The signatures of S3 : the ones AWS publishes, and the ones Storage refuses.

use serde_json::json;

use super::super::form::{Field, Said};
use super::*;

fn asked(method: &str, path: &str, headers: &[(&str, &str)], body: &[u8]) -> Asked {
    Asked {
        method: method.to_owned(),
        path: path.to_owned(),
        query: String::new(),
        headers: headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect(),
        body: Bytes::copy_from_slice(body),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    }
}

const SECRET: &str = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY";
/// 2013-05-24T00:00:00Z, the time of AWS's examples.
const THEN: i64 = 1_369_353_600;

/// The example of « Signature Calculations for the Authorization Header » of S3 (GET Object, with a range).
fn example() -> Asked {
    asked(
        "GET",
        "/test.txt",
        &[
            ("host", "examplebucket.s3.amazonaws.com"),
            ("range", "bytes=0-9"),
            ("x-amz-content-sha256", sign::EMPTY_SHA256),
            ("x-amz-date", "20130524T000000Z"),
            (
                "authorization",
                "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request,SignedHeaders=host;range;x-amz-content-sha256;x-amz-date,Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41",
            ),
        ],
        b"",
    )
}

fn is_right(asked: &Asked, pairs: &[(String, String)], now: i64) -> Result<bool> {
    let (signature, _) = signature_of(asked, pairs, now)?;
    let key = sign::key_of(SECRET, &signature.day, &signature.region, "s3");
    Ok(texts_to_sign(asked, pairs, &signature).iter().any(|text| sign::signed(&key, text) == signature.text))
}

#[test]
fn a_signature_is_checked_as_aws_computes_it() {
    let (signature, place) = signature_of(&example(), &[], THEN).unwrap();
    assert_eq!((signature.access_key.as_str(), signature.region.as_str()), ("AKIAIOSFODNN7EXAMPLE", "us-east-1"));
    assert_eq!(signature.headers, ["host", "range", "x-amz-content-sha256", "x-amz-date"]);
    assert_eq!(place, Place::Headers);
    assert_eq!(is_right(&example(), &[], THEN), Ok(true));
    // Without a header it signed, with another one, for another host.
    let mut without = example();
    without.headers.retain(|(name, _)| name != "range");
    assert_eq!(is_right(&without, &[], THEN), Ok(false));
    without.headers.push(("range".to_owned(), "bytes=0-10".to_owned()));
    assert_eq!(is_right(&without, &[], THEN), Ok(false));
    // Behind a proxy which says for which host it was asked.
    let mut behind = example();
    behind.headers[0].1 = "10.0.0.5:8000".to_owned();
    assert_eq!(is_right(&behind, &[], THEN), Ok(false));
    behind.headers.push(("x-forwarded-host".to_owned(), "ExampleBucket.s3.amazonaws.com".to_owned()));
    behind.headers.push(("x-forwarded-port".to_owned(), "443".to_owned()));
    assert_eq!(is_right(&behind, &[], THEN), Ok(true));
}

#[test]
fn a_link_is_checked_as_aws_computes_it() {
    let query = "X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Credential=AKIAIOSFODNN7EXAMPLE%2F20130524%2Fus-east-1%2Fs3%2Faws4_request&X-Amz-Date=20130524T000000Z&X-Amz-Expires=86400&X-Amz-SignedHeaders=host&X-Amz-Signature=aeeed9bbccd4d02ee5c0109b86d86835f995330da4c265957d157751f604d404";
    let pairs = am_supabase::rest::parse::pairs(query);
    let request = asked("GET", "/test.txt", &[("host", "examplebucket.s3.amazonaws.com")], b"");
    assert_eq!(is_right(&request, &pairs, THEN + 86_400), Ok(true));
    assert_eq!(is_right(&request, &pairs, THEN + 86_401).unwrap_err().code, "ExpiredToken");
    let with = |name: &str, value: &str| -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(found, was)| (found.clone(), if found == name { value.to_owned() } else { was.clone() }))
            .collect()
    };
    for expires in ["0", "x", "604801", "010", "-1", ""] {
        let error = is_right(&request, &with("X-Amz-Expires", expires), THEN).unwrap_err();
        assert_eq!(error.message, "Invalid expiration", "{expires}");
    }
    assert_eq!(
        is_right(&request, &with("X-Amz-Date", "20130230T000000Z"), THEN).unwrap_err().message,
        "Invalid request date"
    );
}

#[test]
fn a_request_of_another_time_is_refused() {
    for (now, code) in [(THEN + 901, "RequestTimeTooSkewed"), (THEN - 901, "RequestTimeTooSkewed")] {
        assert_eq!(signature_of(&example(), &[], now).unwrap_err().code, code);
    }
    assert!(signature_of(&example(), &[], THEN + 900).is_ok());
    let nobody = signature_of(&asked("GET", "/", &[], b""), &[], THEN).unwrap_err();
    assert_eq!((nobody.status.as_str(), nobody.message.as_str()), ("403", "Missing signature"));
    let mut odd = example();
    odd.headers.retain(|(name, _)| name != "x-amz-date");
    assert_eq!(signature_of(&odd, &[], THEN).unwrap_err().message, "Invalid signature format");
}

#[test]
fn paths_are_signed_as_s3_writes_them() {
    assert_eq!(canonical_path("/storage/v1/s3/b/a%20b/c+d.txt"), "/storage/v1/s3/b/a%20b/c%2Bd.txt");
    assert_eq!(canonical_path("/b/caf%C3%A9"), "/b/caf%C3%A9");
}

fn signed() -> Signed {
    let key = sign::key_of(SECRET, "20130524", "us-east-1", "s3");
    let first = "4f232c4386841ef735655705268965c44a0e4690baa4adea153f7db9fa80a0a9".to_owned();
    let caller = Caller {
        role: String::new(),
        claims: serde_json::Map::new(),
        user_token: None,
        key: KeyKind::Secret,
        has_token: true,
    };
    let chain = (key, "20130524T000000Z".to_owned(), "20130524/us-east-1/s3/aws4_request".to_owned(), first);
    Signed { caller, headers: vec!["host".to_owned()], of_the_link: Vec::new(), form: None, chain }
}

/// The example of « Transferring Payload in Multiple Chunks » of S3 : 66560 letters `a` in pieces of 65536, 1024 and 0.
#[test]
fn pieces_are_checked_as_aws_signs_them() {
    let pieces = [
        (65536, "ad80c730a21e5b8d04586a2213dd63b9a0e99e0e2307b0ade35a65485a288648"),
        (1024, "0055627c9e194cb4542bae2aa5492e3c1575bbb81b612b7d234b86a503ef5497"),
        (0, "b6c6ea8a5354eaf15b3cb7646744f4275b71ea724fed81ceb9323e279d449df9"),
    ];
    let mut body = Vec::new();
    for (size, signature) in pieces {
        body.extend_from_slice(format!("{size:x};chunk-signature={signature}\r\n").as_bytes());
        body.extend(std::iter::repeat_n(b'a', size));
        body.extend_from_slice(b"\r\n");
    }
    let headers = [
        ("x-amz-content-sha256", "STREAMING-AWS4-HMAC-SHA256-PAYLOAD"),
        ("content-encoding", "aws-chunked"),
        ("x-amz-decoded-content-length", "66560"),
    ];
    let read = signed().body(&asked("PUT", "/k", &headers, &body)).unwrap();
    assert!(read.len() == 66560 && read.iter().all(|byte| *byte == b'a'));
    let refused =
        |headers: &[(&str, &str)], body: &[u8]| signed().body(&asked("PUT", "/k", headers, body)).unwrap_err();
    // A letter which changed on the way, a piece which was left out, another length.
    let mut changed = body.clone();
    changed[200] = b'b';
    assert_eq!(refused(&headers, &changed).code, "SignatureDoesNotMatch");
    let start = memchr::memmem::find(&body, b"400;").unwrap();
    let end = memchr::memmem::find(&body, b"0;chunk-signature=b6").unwrap();
    let left_out = [&body[..start], &body[end..]].concat();
    assert_eq!(refused(&headers, &left_out).code, "SignatureDoesNotMatch");
    assert_eq!(refused(&headers[..2], &body).code, "MissingContentLength");
    let mut other = headers;
    other[2].1 = "66559";
    assert_eq!(refused(&other, &body).code, "EntityTooLarge");
    other[2].1 = "66561";
    assert_eq!(refused(&other, &body).code, "EntityTooSmall");
    assert_eq!(refused(&headers, &body[..100]).message, "Unexpected end of chunk data");
    assert_eq!(refused(&headers, b"5\r\nhello\r\n0\r\n\r\n").message, "Missing chunk signature");
}

#[test]
fn pieces_without_a_signature_end_with_a_trailer() {
    let read = |length: &str, body: &[u8]| {
        let headers =
            [("x-amz-content-sha256", "STREAMING-UNSIGNED-PAYLOAD-TRAILER"), ("x-amz-decoded-content-length", length)];
        signed().body(&asked("PUT", "/k", &headers, body)).map(|bytes| bytes.to_vec()).map_err(|error| error.message)
    };
    assert_eq!(
        read("11", b"5\r\nhello\r\n6\r\n world\r\n0\r\nx-amz-checksum-crc32:AAAA\r\n\r\n"),
        Ok(b"hello world".to_vec())
    );
    assert_eq!(read("11", b"b\r\nhello world\r\n0\r\n\r\n"), Ok(b"hello world".to_vec()));
    assert_eq!(read("0", b"0\r\n\r\n"), Ok(Vec::new()));
    assert_eq!(read("1", b"zz\r\nx"), Err("Invalid chunk size".to_owned()));
    assert_eq!(read("5", b"5\r\nhelloX"), Err("Missing CRLF after chunk data".to_owned()));
    assert_eq!(read("5", b"5\r\nhello\r\n"), Err("Missing final chunk".to_owned()));
    assert_eq!(read("5", b"5\r\nhello\r\n0\r\na:b"), Err("Incomplete trailer section".to_owned()));
    // A client which says it in the encoding alone, and a body which is one.
    let in_pieces = [("content-encoding", "aws-chunked")];
    assert_eq!(&signed().body(&asked("PUT", "/k", &in_pieces, b"2\r\nhi\r\n0\r\n\r\n")).unwrap()[..], b"hi");
    assert_eq!(&signed().body(&asked("PUT", "/k", &[], b"2\r\nhi")).unwrap()[..], b"2\r\nhi");
}

#[test]
fn a_header_somebody_added_on_the_way_is_refused() {
    let guarded = |name: &str| name.starts_with("x-amz-");
    assert!(signed().covers(&asked("PUT", "/k", &[("host", "a"), ("cache-control", "x")], b""), guarded).is_ok());
    let added = signed().covers(&asked("PUT", "/k", &[("x-amz-meta-by", "me")], b""), guarded).unwrap_err();
    assert_eq!(added.message, "The \"x-amz-meta-by\" header must be included in the request's SignedHeaders");
}

fn form(policy: &Value, fields: &[(&str, &str)]) -> Form {
    use base64::Engine as _;
    let policy = base64::engine::general_purpose::STANDARD.encode(policy.to_string());
    let fields = fields.iter().copied().chain([("Policy", policy.as_str())]);
    let field = |(name, value): (&str, &str)| Field {
        name: name.to_owned(),
        said: Said::Text(value.to_owned()),
        is_before: true,
    };
    Form { fields: fields.map(field).collect(), is_whole: true, ..Form::default() }
}

#[test]
fn a_form_carries_what_its_policy_lets_it() {
    let until = "2013-05-25T00:00:00.000Z";
    let policy = json!({ "expiration": until, "conditions": [
        { "bucket": "b" }, ["starts-with", "$key", "u/"], ["eq", "$Content-Type", "image/png"], ["content-length-range", 1, "10"],
    ] });
    let fields = [("key", "u/a.png"), ("content-type", "image/png"), ("X-Amz-Date", "x"), ("x-ignore-me", "1")];
    assert_eq!(policy_holds(&form(&policy, &fields), "b", THEN), Ok(Some((1, 10))));
    let refused = |policy: &Value, fields: &[(&str, &str)], bucket: &str, now: i64| {
        policy_holds(&form(policy, fields), bucket, now).unwrap_err().message
    };
    assert_eq!(refused(&policy, &fields, "c", THEN), "Policy condition failed: \"bucket\" does not match");
    assert_eq!(refused(&policy, &fields, "b", THEN + 86_401), "The provided token has expired.");
    let other = [("key", "a.png"), ("content-type", "image/png")];
    assert_eq!(refused(&policy, &other, "b", THEN), "Policy condition failed: \"key\" does not start with \"u/\"");
    let more = [("key", "u/a"), ("content-type", "image/png"), ("x-amz-meta-by", "me")];
    assert_eq!(
        refused(&policy, &more, "b", THEN),
        "Policy condition failed: field \"x-amz-meta-by\" is not covered by the policy"
    );
    for (policy, said) in [
        (json!({ "conditions": [] }), "Missing policy expiration"),
        (json!({ "expiration": "x", "conditions": [] }), "Invalid policy expiration"),
        (json!({ "expiration": until }), "Invalid policy conditions"),
        (json!({ "expiration": until, "conditions": [["like", "$key", "x"]] }), "Unsupported policy condition"),
        (json!({ "expiration": until, "conditions": [["eq", "key", "x"]] }), "Invalid policy condition"),
        (
            json!({ "expiration": until, "conditions": [["content-length-range", 5, 1]] }),
            "Invalid content-length-range condition",
        ),
        (json!("x"), "Invalid POST policy"),
    ] {
        assert_eq!(refused(&policy, &[], "b", THEN), said);
    }
}
