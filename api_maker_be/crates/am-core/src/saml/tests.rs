//! SAML : the metadata of a provider, the request, and responses checked whole ; what an attacker changes, wraps or
//! signs with another key is refused.

use base64::engine::general_purpose::STANDARD;

use super::testing::{Said, TestProvider};
use super::*;

const ACS: &str = "https://project.test/auth/v1/sso/saml/acs";
const SP: &str = "https://project.test/auth/v1/sso/saml/metadata";

fn said(now: i64) -> Said {
    Said {
        acs: ACS.to_owned(),
        audience: SP.to_owned(),
        in_response_to: Some("id-request-1".to_owned()),
        name_id: "ann@corp.test".to_owned(),
        name_id_format: EMAIL_ADDRESS.to_owned(),
        attributes: vec![
            ("email".to_owned(), vec!["Ann@Corp.test".to_owned()]),
            ("groups".to_owned(), vec!["admins".to_owned(), "people".to_owned()]),
        ],
        now,
        sign_assertion: true,
        sign_response: false,
        issuer: None,
    }
}

fn expected<'a>(provider: &'a IdentityProvider, now: i64) -> Expected<'a> {
    Expected { entity_id: SP, acs: ACS, provider, request_id: Some("id-request-1"), keys: &[], takes_sha1: false, now }
}

#[test]
fn the_metadata_of_a_provider_is_read() {
    let test = TestProvider::rsa("https://idp.test/metadata", "https://idp.test/sso");
    let provider = identity_provider(&test.metadata()).unwrap();
    assert_eq!(provider.entity_id, "https://idp.test/metadata");
    assert_eq!(provider.redirect_location.as_deref(), Some("https://idp.test/sso"));
    assert_eq!(provider.certificates, vec![test.certificate.clone()]);
    assert!(!provider.wants_signed_requests);
    assert!(identity_provider("<x/>").unwrap_err().0.contains("EntityDescriptor"));
    let without_certificate = test.metadata().replace("use=\"signing\"", "use=\"encryption\"");
    assert!(identity_provider(&without_certificate).unwrap_err().0.contains("certificate"));
    let wrapped = format!(
        "<md:EntitiesDescriptor xmlns:md=\"{METADATA}\">{}</md:EntitiesDescriptor>",
        test.metadata().replace("<?xml version=\"1.0\"?>\n", "")
    );
    assert_eq!(identity_provider(&wrapped).unwrap().entity_id, "https://idp.test/metadata");
}

#[test]
fn the_request_goes_deflated_and_signed() {
    use std::io::Read as _;
    let request = authn_request(SP, ACS, "https://idp.test/sso", "id-1", 1_700_000_000, None);
    assert!(request.contains("AssertionConsumerServiceURL=\"https://project.test/auth/v1/sso/saml/acs\""));
    assert!(request.contains(PERSISTENT));
    xml::parse(&request).unwrap();
    let key = crate::oidc::tests::rsa_pair();
    let url = redirect_url("https://idp.test/sso?tenant=t", &request, "relay-1", Some(Signer::Sha256(&key))).unwrap();
    assert!(url.starts_with("https://idp.test/sso?tenant=t&SAMLRequest="));
    let query = url.split_once("tenant=t&").unwrap().1;
    let pairs: Vec<(String, String)> = url::form_urlencoded::parse(query.as_bytes()).into_owned().collect();
    let value = |name: &str| pairs.iter().find(|(found, _)| found == name).map(|(_, value)| value.clone()).unwrap();
    let mut inflated = String::new();
    flate2::read::DeflateDecoder::new(&STANDARD.decode(value("SAMLRequest")).unwrap()[..])
        .read_to_string(&mut inflated)
        .unwrap();
    assert_eq!(inflated, request);
    assert_eq!(value("RelayState"), "relay-1");
    assert_eq!(value("SigAlg"), signature::RSA_SHA256);
    // The signature is the one of the query before it, as the binding says.
    let signed = query.split("&Signature=").next().unwrap();
    let public: ring::signature::RsaPublicKeyComponents<Vec<u8>> = key.public().into();
    assert!(crate::oidc::rsa_verifies(
        &public.n,
        &public.e,
        "RS256",
        signed.as_bytes(),
        &STANDARD.decode(value("Signature")).unwrap()
    ));
    let unsigned = redirect_url("https://idp.test/sso", &request, "", None).unwrap();
    assert!(!unsigned.contains("Signature") && !unsigned.contains("RelayState"));
    let service = ServiceProvider {
        entity_id: SP,
        acs: ACS,
        slo: "https://project.test/slo",
        certificate: None,
        next: None,
        decrypts: true,
        valid_until: (1_700_000_000, 1_600_000_000),
    };
    let metadata = service_provider_metadata(&service);
    assert!(!metadata.contains("KeyDescriptor") && !metadata.contains("cacheDuration"));
    assert!(metadata.contains("validUntil=\"2023-11-14T22:13:20Z\"") && metadata.contains("2020-09-13T12:26:40Z"));
    xml::parse(&metadata).unwrap();
    let both = ServiceProvider { certificate: Some(b"one"), next: Some(b"two"), ..service };
    let metadata = service_provider_metadata(&both);
    assert_eq!(metadata.matches("use=\"signing\"").count(), 2, "the key which comes next is known before it is used");
    assert_eq!(metadata.matches("use=\"encryption\"").count(), 2);
    assert!(metadata.contains("cacheDuration=\"PT1H\""));
    xml::parse(&metadata).unwrap();
}

#[test]
fn a_signed_assertion_or_response_is_taken() {
    let now = chrono::Utc::now().timestamp();
    for test in [
        TestProvider::rsa("https://idp.test/metadata", "https://idp.test/sso"),
        TestProvider::ec("https://idp.test/metadata", "https://idp.test/sso"),
    ] {
        let provider = identity_provider(&test.metadata()).unwrap();
        let assertion = read_response(&test.response(&said(now)), &expected(&provider, now)).unwrap();
        assert_eq!(assertion.name_id, "ann@corp.test");
        assert_eq!(assertion.name_id_format, EMAIL_ADDRESS);
        assert_eq!(assertion.values("GROUPS").collect::<Vec<_>>(), ["admins", "people"], "whatever the letters");
        assert!(assertion.session_index.is_some());
        let mut both = said(now);
        both.sign_response = true;
        read_response(&test.response(&both), &expected(&provider, now)).unwrap();
        let mut response_only = said(now);
        response_only.sign_assertion = false;
        response_only.sign_response = true;
        read_response(&test.response(&response_only), &expected(&provider, now)).unwrap();
    }
}

#[test]
fn what_an_attacker_changes_is_refused() {
    let now = chrono::Utc::now().timestamp();
    let test = TestProvider::rsa("https://idp.test/metadata", "https://idp.test/sso");
    let provider = identity_provider(&test.metadata()).unwrap();
    let refused = |xml: &str| read_response(&STANDARD.encode(xml), &expected(&provider, now)).unwrap_err().0;
    let good = test.response_xml(&said(now));
    // Another user, after the signature.
    assert!(refused(&good.replace(">ann@corp.test<", ">eve@corp.test<")).contains("digest"));
    // Nothing signed.
    let mut unsigned = said(now);
    unsigned.sign_assertion = false;
    assert!(refused(&test.response_xml(&unsigned)).contains("signed"));
    // Signed by a key the metadata does not have.
    let stranger = TestProvider::ec("https://idp.test/metadata", "https://idp.test/sso");
    assert!(refused(&stranger.response_xml(&said(now))).contains("certificate"));
    // Wrapped : the signed assertion hidden in an extension, an unsigned one in its place.
    let assertion_start = good.find("<saml:Assertion").unwrap();
    let assertion_end = good.find("</saml:Assertion>").unwrap() + "</saml:Assertion>".len();
    let signed_assertion = &good[assertion_start..assertion_end];
    let evil =
        test.assertion(&Said { name_id: "eve@corp.test".to_owned(), sign_assertion: false, ..said(now) }, "_evil");
    let wrapped = format!(
        "{}<samlp:Extensions>{signed_assertion}</samlp:Extensions>{evil}{}",
        &good[..assertion_start],
        &good[assertion_end..]
    );
    assert!(refused(&wrapped).contains("signed"));
    // Two assertions ; one id twice.
    let twice = format!("{}{signed_assertion}{}", &good[..assertion_end], &good[assertion_end..]);
    assert!(refused(&twice).contains("twice"));
    // For another service provider, another request, too late, another issuer, not a success.
    assert!(
        refused(&test.response_xml(&Said { audience: "https://other.test".to_owned(), ..said(now) }))
            .contains("audience")
    );
    assert!(
        refused(&test.response_xml(&Said { in_response_to: Some("id-other".to_owned()), ..said(now) }))
            .contains("another request")
    );
    assert!(refused(&test.response_xml(&said(now - 3600))).contains("too long ago"));
    assert!(
        refused(&test.response_xml(&Said { issuer: Some("https://evil.test".to_owned()), ..said(now) }))
            .contains("issuer")
    );
    assert!(
        refused(&test.response_xml(&Said { acs: "https://evil.test/acs".to_owned(), ..said(now) }))
            .contains("for https://evil.test/acs")
    );
    let failed = good.replace("status:Success", "status:Requester");
    assert!(refused(&failed).contains("Requester"));
    // One which was sent unasked may name a request : the provider forgot its state on the way.
    let unasked = Expected { request_id: None, ..expected(&provider, now) };
    assert!(read_response(&STANDARD.encode(&good), &unasked).is_ok());
    // It arrives within a minute and a half, whoever has it.
    let late = Expected { now: now + 91, ..expected(&provider, now) };
    assert!(read_response(&STANDARD.encode(&good), &late).unwrap_err().0.contains("too long ago"));
    // A DTD is never read.
    assert!(
        refused(&format!("<!DOCTYPE x [<!ENTITY e SYSTEM \"file:///etc/passwd\">]>{good}")).contains("document type")
    );
}

/// A comment inside the name id (CVE-2017-11427) : what is read is the whole text which was signed, not the part
/// before the comment.
#[test]
fn a_comment_does_not_cut_the_name_signed() {
    let now = chrono::Utc::now().timestamp();
    let test = TestProvider::rsa("https://idp.test/metadata", "https://idp.test/sso");
    let provider = identity_provider(&test.metadata()).unwrap();
    let good = test.response_xml(&Said { name_id: "admin@corp.test.evil.test".to_owned(), ..said(now) });
    let commented = good.replace(">admin@corp.test.evil.test<", ">admin@corp.test<!---->.evil.test<");
    let assertion = read_response(&STANDARD.encode(commented), &expected(&provider, now)).unwrap();
    assert_eq!(assertion.name_id, "admin@corp.test.evil.test");
}

#[test]
fn an_encrypted_assertion_is_opened_with_the_key_of_the_service() {
    use am_crypto::saml_key::SamlKey;
    let now = chrono::Utc::now().timestamp();
    let test = TestProvider::rsa("https://idp.test/metadata", "https://idp.test/sso");
    let provider = identity_provider(&test.metadata()).unwrap();
    let good = test.response_xml(&said(now));
    let (start, end) = (good.find("<saml:Assertion").unwrap(), good.find("</saml:Assertion>").unwrap() + 17);
    let encrypted = |service: &[u8]| {
        let sealed = testing::encrypted(&good[start..end], service);
        STANDARD.encode(format!("{}{sealed}{}", &good[..start], &good[end..]))
    };
    let (key, public) = testing::service_key();
    let other: String =
        include_str!("../supabase/testdata/idp_key.pem").lines().filter(|line| !line.starts_with("-----")).collect();
    let other = SamlKey::from_der(&STANDARD.decode(other).unwrap()).unwrap();
    let key = SamlKey::from_der(&key).unwrap();
    let with = |keys: &[&SamlKey]| {
        read_response(&encrypted(&public), &Expected { keys, ..expected(&provider, now) }).map(|read| read.name_id)
    };
    assert_eq!(with(&[&key]), Ok("ann@corp.test".to_owned()));
    assert_eq!(
        with(&[&other, &key]),
        Ok("ann@corp.test".to_owned()),
        "the key before, while a new one takes its place"
    );
    assert!(with(&[&other]).unwrap_err().0.contains("another key"));
    assert!(with(&[]).unwrap_err().0.contains("allow_encrypted_assertions"));
}

#[test]
fn a_duration_is_read_as_xml_writes_it() {
    let of = |text: &str| duration_of(text);
    assert_eq!(of("PT1H"), Some(3600));
    assert_eq!(of("P1DT2H3M4.5S"), Some(86400 + 7384));
    assert_eq!(of("P1M"), Some(30 * 86400));
    assert_eq!(of("PT1M"), Some(60));
    for none in ["", "P", "1H", "P1H", "PT1", "PTxS"] {
        assert_eq!(of(none), None, "{none}");
    }
}
