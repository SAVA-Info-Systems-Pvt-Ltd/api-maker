//! What a request sends encrypted (`x-am-encrypted-payload`).
//!
//! A frontend which shares a secret with its account (`common.secretFETransfer` of the default secret, with
//! `common.encryptionAlgorithmFETransfer`) can send the body and the query of a request encrypted :
//! `{ dataEncFE: <text> }`, where the text is the encrypted JSON of `{ data, createdAt }`. Once the caller was
//! checked the request goes on with `data` in its place, as long as `createdAt` is not older than the account
//! allows (`common.feTransferDataValidityInSeconds`). An API can be set to take nothing else
//! (`acceptOnlyEncryptedData`).
//!
//! The other way round, a caller can ask for the answer encrypted with the same secret
//! (`x-am-get-encrypted-data`) : [`answer_sealing`] and [`seal_answer`]. Every kind of API does it the same way :
//! the APIs of tables, custom APIs and system APIs.

use am_crypto::passphrase::{self, Cipher};
use am_value::js::object;
use am_value::js::value::{is_empty, is_truthy, to_number, to_text, type_of};
use bson::{Bson, Document, doc};

use crate::app::App;
use crate::consts::{header, status};
use crate::error::{Outcome, ResponseError, Thrown};
use crate::messages::{message, message_with};
use crate::request::{ApiRequest, Common};
use crate::response::Envelope;

/// What a caller asks of the data of an answer (`x-am-get-encrypted-data`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sealing {
    /// `get_data_and_encryption` (and any other value but `no_encryption`) : the data, and the same data encrypted
    /// beside it as `encryptedData`.
    Beside,
    /// `get_only_encryption` : the data encrypted only, `data` is `null`.
    Only,
}

/// Whether the caller asks for the data of the answer in encrypted form, and how. A call API Maker makes itself
/// never does : its answer is read by API Maker.
#[must_use]
pub fn answer_sealing(request: &ApiRequest, am: &Common) -> Option<Sealing> {
    let mode =
        request.header(header::GET_ENCRYPTED_DATA).filter(|mode| !mode.is_empty() && *mode != "no_encryption")?;
    if am.internals.is_internal_api_call {
        return None;
    }
    Some(if mode == "get_only_encryption" { Sealing::Only } else { Sealing::Beside })
}

/// Puts the data of an answer, encrypted, into its envelope (`setValueInResponseBasedOnHeaderGetEncryptedData`) :
/// the JSON of `data`, encrypted with the algorithm and the secret the account keeps for what it exchanges with
/// its frontends (`common.encryptionAlgorithmFETransfer`, `common.secretFETransfer` of the default secret). An
/// answer without data is left as it is.
///
/// # Errors
///
/// Errors for the caller when the account keeps no such secret, or names an algorithm which is not known : the
/// answer is an error then, the data is not sent at all.
pub fn seal_answer(
    app: &App,
    am: &Common,
    envelope: &mut Envelope,
    sealing: Sealing,
) -> Result<(), Vec<ResponseError>> {
    let keys = am.secret.as_ref().map(|secret| app.keys_of_secret(secret).ok());
    let keys = keys.as_ref().map(|keys| keys.as_deref().and_then(|keys| keys.as_ref().ok()));
    seal_with(keys, envelope, sealing)
}

/// [`seal_answer`] with the keys of the default secret : `None` without a default secret, `Some(None)` for a
/// secret whose keys can not be read.
fn seal_with(
    keys: Option<Option<&Document>>,
    envelope: &mut Envelope,
    sealing: Sealing,
) -> Result<(), Vec<ResponseError>> {
    let Some(data) = envelope.get("data").filter(|data| is_truthy(data)) else { return Ok(()) };
    let invalid = |id: &str, algorithm: &str| {
        let text = message_with(id, &[("field", ""), ("algorithm", algorithm)]);
        doc! { "type": "invalidValue", "field": "", "message": text, "code": status::BAD_REQUEST }
    };
    let Some(keys) = keys else { return Err(vec![invalid("AM_00025", "")]) };
    let common = keys.and_then(|keys| keys.get_document("common").ok());
    let kept = |name: &str| common.and_then(|common| common.get(name)).filter(|value| is_truthy(value)).map(to_text);
    let algorithm = kept("encryptionAlgorithmFETransfer").unwrap_or_default().to_uppercase();
    let pass = kept("secretFETransfer").unwrap_or_default();
    if algorithm.is_empty() || pass.is_empty() {
        let mut errors = Vec::new();
        if algorithm.is_empty() {
            errors.push(invalid("AM_00027", ""));
        }
        if pass.is_empty() {
            errors.push(invalid("AM_00029", ""));
        }
        return Err(errors);
    }
    let cipher = match algorithm.as_str() {
        "AES" => Cipher::Aes,
        "RC4" => Cipher::Rc4,
        "TRIPLEDES" => Cipher::TripleDes,
        // A hashing algorithm is known, and encrypts nothing : only who asked for the data alone loses it.
        "SHA256" => {
            if sealing == Sealing::Only {
                envelope.insert("data", Bson::Null);
            }
            return Ok(());
        }
        _ => return Err(vec![invalid("AM_00026", &algorithm)]),
    };
    let text = passphrase::encrypt(cipher, &am_value::json::to_string(data), &pass).map_err(|_| {
        vec![doc! { "message": "Unable to perform 'encryption' operation.", "systemMessage": "Malformed UTF-8 data" }]
    })?;
    envelope.insert("encryptedData", text);
    if sealing == Sealing::Only {
        envelope.insert("data", Bson::Null);
    }
    Ok(())
}

/// What reading an encrypted request needs of its account and of its API.
#[derive(Debug, Clone, Copy)]
struct Of<'a> {
    /// The keys of the default secret of the account, when they could be read.
    keys: Option<&'a Document>,
    /// How long what was sent stays valid when the secret does not say, in seconds.
    default_validity: f64,
    /// The id of the API, for the caller who has to be told that it only takes what is encrypted.
    api: &'a str,
    /// The caller is let through whatever the API takes : the admin panel, and a caller who was checked before.
    let_through: bool,
}

/// Puts what a request sent encrypted in the place of its body and of its query
/// (`setPayloadFromEncryptedUserData`). `only_encrypted` says that the API takes nothing else.
///
/// # Errors
///
/// Errors for the caller : what was sent can not be read, is too old, or is not encrypted where it has to be.
pub(crate) fn read(app: &App, request: &mut ApiRequest, am: &Common, only_encrypted: bool) -> Outcome<()> {
    // Nearly every request : nothing is encrypted, and nothing has to be.
    if !only_encrypted && !request.header_is_true(header::ENCRYPTED_PAYLOAD) {
        return Ok(());
    }
    let keys = am.secret.as_ref().and_then(|secret| app.keys_of_secret(secret).ok());
    #[expect(clippy::cast_precision_loss, reason = "a number of seconds")]
    let default_validity = app.settings.am.fe_transfer_data_validity_in_seconds_default as f64;
    let of = Of {
        keys: keys.as_deref().and_then(|keys| keys.as_ref().ok()),
        default_validity,
        api: &am.api.id,
        let_through: am.internals.skip_api_access_check || am.internals.is_fe_request,
    };
    decrypted(request, of, only_encrypted, bson::DateTime::now().timestamp_millis())
}

fn decrypted(request: &mut ApiRequest, of: Of<'_>, only_encrypted: bool, now: i64) -> Outcome<()> {
    let sent_encrypted = request.header_is_true(header::ENCRYPTED_PAYLOAD);
    // An API which takes nothing else says so to a caller from outside.
    if only_encrypted && !of.let_through && !sent_encrypted {
        let text = format!(
            "Please provide '{}' header value as 'true' and encrypted values of body and query params, as this API '{}' supports only encrypted payload.",
            header::ENCRYPTED_PAYLOAD,
            of.api
        );
        return Err(Thrown::Errors(vec![doc! { "message": text, "code": status::BAD_REQUEST }]));
    }
    if !sent_encrypted {
        return Ok(());
    }

    // What the account keeps for what it exchanges with its frontends.
    let common = of.keys.and_then(|keys| keys.get_document("common").ok());
    let kept = |name: &str| common.and_then(|common| common.get(name)).filter(|value| is_truthy(value));
    let algorithm = kept("encryptionAlgorithmFETransfer").map(to_text);
    let pass = kept("secretFETransfer").map(to_text);
    let validity = kept("feTransferDataValidityInSeconds").map_or(of.default_validity, to_number);
    let refused = |id: &str| {
        let text = message(id, &[]);
        Thrown::Errors(vec![doc! { "code": status::BAD_REQUEST, "message": text }])
    };

    let is_post_or_put = matches!(request.method.as_str(), "POST" | "PUT");
    let is_get_or_delete = matches!(request.method.as_str(), "GET" | "DELETE");
    for of_body in [true, false] {
        let part = if of_body { &mut request.body } else { &mut request.query };
        let sent = match &*part {
            Bson::Document(sent) => match sent.get("dataEncFE") {
                Some(Bson::String(sent)) => Some(sent.clone()),
                _ => None,
            },
            _ => None,
        };
        let Some(sent) = sent else {
            // Not encrypted : an API which takes nothing else refuses what was sent as it is.
            let has_some = !is_empty(part);
            if only_encrypted && has_some && (is_post_or_put || (is_get_or_delete && !of_body)) {
                let text = "Please provide encrypted payload, as this API supports only encrypted payload.";
                return Err(Thrown::Errors(vec![doc! { "message": text, "code": status::BAD_REQUEST }]));
            }
            continue;
        };
        let (Some(algorithm), Some(pass)) = (&algorithm, &pass) else { return Err(refused("AM_00104")) };
        // What was encrypted with another secret decrypts to nothing, to bytes which are no text, or to a few
        // letters which are no JSON : all three are the same mistake of the caller.
        let plain = match algorithm.as_str() {
            "AES" => passphrase::decrypt(Cipher::Aes, &sent, pass).ok(),
            "RC4" => passphrase::decrypt(Cipher::Rc4, &sent, pass).ok(),
            "TRIPLEDES" => passphrase::decrypt(Cipher::TripleDes, &sent, pass).ok(),
            // What only hashes takes nothing back : the text is read as it came.
            "SHA256" => Some(sent),
            _ => None,
        };
        let parsed = plain.filter(|plain| !plain.is_empty()).and_then(|plain| am_value::json5::parse(&plain).ok());
        let Some(parsed) = parsed.filter(|parsed| is_truthy(parsed) && type_of(parsed) == "object") else {
            return Err(refused("AM_00103"));
        };
        // When it was made : a text which is a date, and not longer ago than the account allows.
        let created = match object::get(&parsed, "createdAt").as_deref() {
            Some(Bson::String(created)) if !created.is_empty() => am_value::js::date::parse(created),
            _ => None,
        };
        let Some(created) = created else { return Err(refused("AM_00108")) };
        #[expect(clippy::cast_precision_loss, reason = "milliseconds since 1970 fit a double exactly")]
        let age = (now - created) as f64 / 1000.0;
        if age > validity {
            return Err(refused("AM_00106"));
        }
        *part = object::get(&parsed, "data").map_or(Bson::Undefined, std::borrow::Cow::into_owned);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    fn keys() -> Document {
        doc! { "common": {
            "encryptionAlgorithmFETransfer": "AES", "secretFETransfer": "fe pass", "feTransferDataValidityInSeconds": 15,
        } }
    }

    fn of(keys: &Document) -> Of<'_> {
        Of { keys: Some(keys), default_validity: 60.0, api: "SCHEMA_POST_BULK_INSERT", let_through: false }
    }

    /// What a frontend sends : the JSON of the data and of the moment it was made, encrypted.
    fn sealed(data: &Bson, seconds_ago: i64, pass: &str) -> Bson {
        let created = am_value::js::date::iso_string(NOW - seconds_ago * 1000).unwrap_or_default();
        let json = am_value::json::to_string(&bson!({ "data": data.clone(), "createdAt": created }));
        bson!({ "dataEncFE": passphrase::encrypt(Cipher::Aes, &json, pass).unwrap_or_default() })
    }

    fn request(method: &str, encrypted: bool, body: Bson, query: Bson) -> ApiRequest {
        let headers = if encrypted {
            doc! { "x-am-encrypted-payload": "TRUE" }
        } else {
            doc! {}
        };
        ApiRequest { method: method.to_owned(), headers, body, query, ..ApiRequest::default() }
    }

    fn said(outcome: Outcome<()>) -> String {
        match outcome {
            Err(Thrown::Errors(errors)) => errors[0].get_str("message").unwrap_or_default().to_owned(),
            other => panic!("an error for the caller, not {other:?}"),
        }
    }

    #[test]
    fn what_was_sent_encrypted_takes_the_place_of_the_body_and_of_the_query() {
        let keys = keys();
        let row = bson!({ "name": "Ada", "tags": [1, 2] });
        let mut sent =
            request("POST", true, sealed(&row, 5, "fe pass"), sealed(&bson!({ "select": "name" }), 0, "fe pass"));
        decrypted(&mut sent, of(&keys), false, NOW).expect("read");
        assert_eq!(sent.body, row);
        assert_eq!(sent.query, bson!({ "select": "name" }));

        // One of the two, and data of any kind : what is not encrypted stays as it was sent.
        let mut sent = request("POST", true, sealed(&bson!([1, "two"]), 0, "fe pass"), bson!({ "page": "2" }));
        decrypted(&mut sent, of(&keys), false, NOW).expect("read");
        assert_eq!((sent.body, sent.query), (bson!([1, "two"]), bson!({ "page": "2" })));
        // Without the header nothing is read.
        let body = sealed(&row, 0, "fe pass");
        let mut sent = request("POST", false, body.clone(), Bson::Undefined);
        decrypted(&mut sent, of(&keys), false, NOW).expect("left alone");
        assert_eq!(sent.body, body);
    }

    #[test]
    fn what_can_not_be_read_or_is_too_old_is_refused() {
        let keys = keys();
        let row = bson!({ "name": "Ada" });
        let read = |body: Bson, keys: &Document| {
            said(decrypted(&mut request("POST", true, body, Bson::Undefined), of(keys), false, NOW))
        };
        assert_eq!(read(sealed(&row, 0, "another pass"), &keys), "Unable to decrypt data of 'dataEncFE' field.");
        assert_eq!(
            read(bson!({ "dataEncFE": "not encrypted at all" }), &keys),
            "Unable to decrypt data of 'dataEncFE' field."
        );
        assert_eq!(read(sealed(&row, 16, "fe pass"), &keys), "Payload expired.");
        // The account says how long : without it the installation does.
        let patient = doc! { "common": { "encryptionAlgorithmFETransfer": "AES", "secretFETransfer": "fe pass" } };
        assert_eq!(
            decrypted(
                &mut request("POST", true, sealed(&row, 16, "fe pass"), Bson::Undefined),
                of(&patient),
                false,
                NOW
            ),
            Ok(())
        );
        assert_eq!(read(sealed(&row, 61, "fe pass"), &patient), "Payload expired.");
        // Without the moment it was made.
        let json = am_value::json::to_string(&bson!({ "data": row.clone() }));
        let undated = bson!({ "dataEncFE": passphrase::encrypt(Cipher::Aes, &json, "fe pass").unwrap_or_default() });
        assert!(read(undated, &keys).starts_with("Please provide field 'createdAt' with current time in ISO format"));
        // An account which has no secret for its frontends.
        let nothing = doc! { "common": {} };
        assert_eq!(
            read(sealed(&row, 0, "fe pass"), &nothing),
            "Please provide value of 'encryptionAlgorithmFETransfer' and 'secretFETransfer' in secret."
        );
        // The name of an algorithm is taken as it is written.
        let small = doc! { "common": { "encryptionAlgorithmFETransfer": "aes", "secretFETransfer": "fe pass" } };
        assert_eq!(read(sealed(&row, 0, "fe pass"), &small), "Unable to decrypt data of 'dataEncFE' field.");
    }

    #[test]
    fn an_api_can_take_nothing_but_what_is_encrypted() {
        let keys = keys();
        let row = bson!({ "name": "Ada" });
        let only = |sent: &mut ApiRequest, of: Of<'_>| decrypted(sent, of, true, NOW);
        // The header says that the request is encrypted : without it the caller is told what the API takes.
        let refused = said(only(&mut request("POST", false, row.clone(), Bson::Undefined), of(&keys)));
        assert_eq!(
            refused,
            "Please provide 'x-am-encrypted-payload' header value as 'true' and encrypted values of body and query params, as this API 'SCHEMA_POST_BULK_INSERT' supports only encrypted payload."
        );
        // The admin panel, and a caller who was checked before, send what they like.
        let through = Of { let_through: true, ..of(&keys) };
        assert_eq!(only(&mut request("POST", false, row.clone(), Bson::Undefined), through), Ok(()));
        // With the header, what is not encrypted is refused where the method sends something.
        let plain = "Please provide encrypted payload, as this API supports only encrypted payload.";
        assert_eq!(said(only(&mut request("POST", true, row.clone(), Bson::Undefined), of(&keys))), plain);
        assert_eq!(said(only(&mut request("PUT", true, bson!({}), bson!({ "upsert": "true" })), of(&keys))), plain);
        assert_eq!(said(only(&mut request("GET", true, Bson::Undefined, bson!({ "find": "{}" })), of(&keys))), plain);
        assert_eq!(only(&mut request("GET", true, row.clone(), bson!({})), of(&keys)), Ok(()));
        assert_eq!(only(&mut request("POST", true, bson!({}), Bson::Undefined), of(&keys)), Ok(()));
        let mut sent = request("POST", true, sealed(&row, 0, "fe pass"), Bson::Undefined);
        assert_eq!(only(&mut sent, of(&keys)), Ok(()));
        assert_eq!(sent.body, row);
    }

    /// An envelope of a call which worked, with this data.
    fn envelope(data: Bson) -> Envelope {
        doc! { "success": true, "statusCode": 200, "data": data, "meta": { "executionTimeMS": 1 } }
    }

    /// The messages of errors for the caller.
    fn messages(errors: &[ResponseError]) -> Vec<String> {
        errors.iter().map(|error| error.get_str("message").unwrap_or_default().to_owned()).collect()
    }

    #[test]
    fn the_data_of_an_answer_is_sent_encrypted_beside_it_or_alone() {
        let keys = keys();
        let data = bson!({ "rows": [{ "name": "Ada", "age": 36 }], "total": 1 });
        let mut answer = envelope(data.clone());
        seal_with(Some(Some(&keys)), &mut answer, Sealing::Beside).expect("sealed");
        assert_eq!(answer.get("data"), Some(&data));
        let text = answer.get_str("encryptedData").expect("encrypted data");
        let opened = passphrase::decrypt(Cipher::Aes, text, "fe pass").expect("decrypted");
        assert_eq!(am_value::json::parse(&opened).ok(), Some(data.clone()));

        let mut answer = envelope(data.clone());
        seal_with(Some(Some(&keys)), &mut answer, Sealing::Only).expect("sealed");
        assert_eq!(answer.get("data"), Some(&Bson::Null));
        let opened = passphrase::decrypt(Cipher::Aes, answer.get_str("encryptedData").expect("text"), "fe pass");
        assert_eq!(opened.ok().and_then(|opened| am_value::json::parse(&opened).ok()), Some(data));

        // The algorithm is read in any case, and a list of rows is data as much as an object is.
        let small = doc! { "common": { "encryptionAlgorithmFETransfer": "rc4", "secretFETransfer": "p" } };
        let mut answer = envelope(bson!([1, 2]));
        seal_with(Some(Some(&small)), &mut answer, Sealing::Beside).expect("sealed");
        let opened = passphrase::decrypt(Cipher::Rc4, answer.get_str("encryptedData").expect("text"), "p");
        assert_eq!(opened.ok().as_deref(), Some("[1,2]"));
    }

    #[test]
    fn an_answer_without_data_is_left_as_it_is() {
        let keys = keys();
        for data in [Bson::Null, Bson::String(String::new()), Bson::Int32(0), Bson::Boolean(false), Bson::Undefined] {
            let mut answer = envelope(data.clone());
            seal_with(Some(Some(&keys)), &mut answer, Sealing::Only).expect("nothing to seal");
            assert_eq!(answer, envelope(data));
        }
        // Without data nothing is asked of the secret either.
        let mut answer = envelope(Bson::Null);
        assert_eq!(seal_with(None, &mut answer, Sealing::Beside), Ok(()));
    }

    #[test]
    fn an_answer_can_not_be_sealed_without_the_secret_of_the_frontends() {
        let data = bson!({ "a": 1 });
        let tried = |keys: Option<Option<&Document>>| {
            let mut answer = envelope(data.clone());
            let outcome = seal_with(keys, &mut answer, Sealing::Beside);
            assert!(answer.get("encryptedData").is_none());
            outcome.map_err(|errors| messages(&errors))
        };
        // No default secret, a secret whose keys can not be read, keys without the secret of the frontends.
        let no_secret = tried(None).expect_err("refused");
        assert_eq!(no_secret.len(), 1);
        assert_eq!(tried(Some(None)).expect_err("refused").len(), 2);
        let empty = doc! { "common": {} };
        assert_eq!(tried(Some(Some(&empty))).expect_err("refused").len(), 2);
        let no_pass = doc! { "common": { "encryptionAlgorithmFETransfer": "AES" } };
        assert_eq!(tried(Some(Some(&no_pass))).expect_err("refused").len(), 1);
        let unknown = doc! { "common": { "encryptionAlgorithmFETransfer": "rot13", "secretFETransfer": "p" } };
        let said = tried(Some(Some(&unknown))).expect_err("refused");
        assert_eq!(said.len(), 1);
        assert!(said[0].contains("ROT13"), "{said:?}");
        // A hashing algorithm encrypts nothing : the data stays, unless the caller asked for the encrypted data alone.
        let hashing = doc! { "common": { "encryptionAlgorithmFETransfer": "SHA256", "secretFETransfer": "p" } };
        assert_eq!(tried(Some(Some(&hashing))), Ok(()));
        let mut answer = envelope(data);
        assert_eq!(seal_with(Some(Some(&hashing)), &mut answer, Sealing::Only), Ok(()));
        assert_eq!(answer.get("data"), Some(&Bson::Null));
    }

    #[test]
    fn the_caller_says_how_the_answer_is_sealed_and_api_maker_never_asks_for_it() {
        let user = std::sync::Arc::new(doc! { "apiPath": "test" });
        let mut am = Common::of_account(user);
        am.internals.is_internal_api_call = false;
        let asking =
            |mode: &str| ApiRequest { headers: doc! { "x-am-get-encrypted-data": mode }, ..ApiRequest::default() };
        assert_eq!(answer_sealing(&asking("get_only_encryption"), &am), Some(Sealing::Only));
        assert_eq!(answer_sealing(&asking("get_data_and_encryption"), &am), Some(Sealing::Beside));
        assert_eq!(answer_sealing(&asking("anything"), &am), Some(Sealing::Beside));
        assert_eq!(answer_sealing(&asking("no_encryption"), &am), None);
        assert_eq!(answer_sealing(&asking(""), &am), None);
        assert_eq!(answer_sealing(&ApiRequest::default(), &am), None);
        am.internals.is_internal_api_call = true;
        assert_eq!(answer_sealing(&asking("get_only_encryption"), &am), None);
    }
}
