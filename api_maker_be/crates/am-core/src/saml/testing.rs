//! An identity provider of the tests : its metadata, and responses it signs as Okta, Azure AD or Keycloak sign them
//! (an enveloped signature after the issuer, exclusive canonicalization, SHA-256).

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use sha2::Digest as _;

use super::signature::{DSIG, ENVELOPED, EXCLUSIVE, RSA_SHA256, SHA256};
use super::xml::{self, Canonical};
use super::{ASSERTION, METADATA, POST_BINDING, PROTOCOL, REDIRECT_BINDING, escape, instant};

/// What signs : the key of RSA of the tests and its certificate, or a key of P-256 and a certificate made now.
pub(crate) enum Key {
    Rsa(ring::signature::RsaKeyPair),
    Ec(ring::signature::EcdsaKeyPair),
}

/// An identity provider.
pub(crate) struct TestProvider {
    /// Its entity id.
    pub entity_id: String,
    /// Where requests go.
    pub sso: String,
    key: Key,
    /// Its certificate (DER).
    pub certificate: Vec<u8>,
}

fn der_of_pem(pem: &str) -> Vec<u8> {
    let body: String = pem.lines().filter(|line| !line.starts_with("-----")).collect();
    STANDARD.decode(body).expect("Base64")
}

/// What a response says.
#[derive(Clone)]
pub(crate) struct Said {
    pub acs: String,
    pub audience: String,
    pub in_response_to: Option<String>,
    pub name_id: String,
    pub name_id_format: String,
    pub attributes: Vec<(String, Vec<String>)>,
    pub now: i64,
    pub sign_assertion: bool,
    pub sign_response: bool,
    pub issuer: Option<String>,
}

impl TestProvider {
    /// A provider which signs with the key of RSA of the tests.
    pub(crate) fn rsa(entity_id: &str, sso: &str) -> Self {
        let key = der_of_pem(include_str!("../supabase/testdata/idp_key.pem"));
        let pair = ring::signature::RsaKeyPair::from_pkcs8(&key).expect("the key of the tests");
        Self {
            entity_id: entity_id.to_owned(),
            sso: sso.to_owned(),
            key: Key::Rsa(pair),
            certificate: der_of_pem(include_str!("../supabase/testdata/idp_cert.pem")),
        }
    }

    /// A provider which signs with a key of P-256 and a certificate made now.
    pub(crate) fn ec(entity_id: &str, sso: &str) -> Self {
        let made = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).expect("a key");
        let certificate = rcgen::CertificateParams::new(vec!["idp.test".to_owned()])
            .expect("parameters")
            .self_signed(&made)
            .expect("a certificate");
        let pair = ring::signature::EcdsaKeyPair::from_pkcs8(
            &ring::signature::ECDSA_P256_SHA256_FIXED_SIGNING,
            &made.serialize_der(),
            &ring::rand::SystemRandom::new(),
        )
        .expect("read");
        Self {
            entity_id: entity_id.to_owned(),
            sso: sso.to_owned(),
            key: Key::Ec(pair),
            certificate: certificate.der().to_vec(),
        }
    }

    /// Its metadata.
    pub(crate) fn metadata(&self) -> String {
        format!(
            "<?xml version=\"1.0\"?>\n<md:EntityDescriptor xmlns:md=\"{METADATA}\" entityID=\"{entity}\">\n  \
             <md:IDPSSODescriptor WantAuthnRequestsSigned=\"false\" protocolSupportEnumeration=\"{PROTOCOL}\">\n    \
             <md:KeyDescriptor use=\"signing\"><ds:KeyInfo xmlns:ds=\"{DSIG}\"><ds:X509Data><ds:X509Certificate>\n{certificate}\n\
             </ds:X509Certificate></ds:X509Data></ds:KeyInfo></md:KeyDescriptor>\n    \
             <md:NameIDFormat>urn:oasis:names:tc:SAML:1.1:nameid-format:emailAddress</md:NameIDFormat>\n    \
             <md:SingleSignOnService Binding=\"{REDIRECT_BINDING}\" Location=\"{sso}\"/>\n    \
             <md:SingleSignOnService Binding=\"{POST_BINDING}\" Location=\"{sso}\"/>\n  </md:IDPSSODescriptor>\n</md:EntityDescriptor>\n",
            entity = escape(&self.entity_id),
            certificate = STANDARD.encode(&self.certificate),
            sso = escape(&self.sso),
        )
    }

    fn algorithm(&self) -> &'static str {
        match self.key {
            Key::Rsa(_) => RSA_SHA256,
            Key::Ec(_) => "http://www.w3.org/2001/04/xmldsig-more#ecdsa-sha256",
        }
    }

    fn sign_bytes(&self, bytes: &[u8]) -> Vec<u8> {
        let rng = ring::rand::SystemRandom::new();
        match &self.key {
            Key::Rsa(pair) => {
                let mut signature = vec![0_u8; pair.public().modulus_len()];
                pair.sign(&ring::signature::RSA_PKCS1_SHA256, &rng, bytes, &mut signature).expect("signed");
                signature
            }
            Key::Ec(pair) => pair.sign(&rng, bytes).expect("signed").as_ref().to_vec(),
        }
    }

    /// An element (written whole, its namespaces declared on it) with its enveloped signature after its issuer.
    pub(crate) fn signed(&self, element: &str, id: &str, prefixes: &[&str]) -> String {
        let parsed = xml::parse(element).expect("the element of the test");
        let listed: Vec<String> = prefixes.iter().map(|prefix| (*prefix).to_owned()).collect();
        let canonical = xml::canonical(&parsed, &Canonical::Exclusive(listed), None);
        let digest = STANDARD.encode(sha2::Sha256::digest(canonical.as_bytes()));
        let inclusive = if prefixes.is_empty() {
            String::new()
        } else {
            format!("<ec:InclusiveNamespaces xmlns:ec=\"{EXCLUSIVE}\" PrefixList=\"{}\"/>", prefixes.join(" "))
        };
        let info = format!(
            "<ds:SignedInfo xmlns:ds=\"{DSIG}\"><ds:CanonicalizationMethod Algorithm=\"{EXCLUSIVE}\"/>\
             <ds:SignatureMethod Algorithm=\"{algorithm}\"/><ds:Reference URI=\"#{id}\"><ds:Transforms>\
             <ds:Transform Algorithm=\"{ENVELOPED}\"/><ds:Transform Algorithm=\"{EXCLUSIVE}\">{inclusive}</ds:Transform>\
             </ds:Transforms><ds:DigestMethod Algorithm=\"{SHA256}\"/><ds:DigestValue>{digest}</ds:DigestValue>\
             </ds:Reference></ds:SignedInfo>",
            algorithm = self.algorithm(),
        );
        let canonical_info =
            xml::canonical(&xml::parse(&info).expect("SignedInfo"), &Canonical::Exclusive(Vec::new()), None);
        let value = STANDARD.encode(self.sign_bytes(canonical_info.as_bytes()));
        let signature = format!(
            "<ds:Signature xmlns:ds=\"{DSIG}\">{info}<ds:SignatureValue>{value}</ds:SignatureValue>\
             <ds:KeyInfo><ds:X509Data><ds:X509Certificate>{}</ds:X509Certificate></ds:X509Data></ds:KeyInfo></ds:Signature>",
            STANDARD.encode(&self.certificate)
        );
        let after = element.find("</saml:Issuer>").expect("an issuer") + "</saml:Issuer>".len();
        format!("{}{signature}{}", &element[..after], &element[after..])
    }

    /// The assertion of a response, signed or not.
    pub(crate) fn assertion(&self, said: &Said, id: &str) -> String {
        let issuer = said.issuer.clone().unwrap_or_else(|| self.entity_id.clone());
        let answered = said.in_response_to.as_ref().map_or_else(String::new, |id| format!(" InResponseTo=\"{id}\""));
        let attributes: String = said
            .attributes
            .iter()
            .map(|(name, values)| {
                let values: String = values
                    .iter()
                    .map(|value| format!("<saml:AttributeValue xsi:type=\"xs:string\">{}</saml:AttributeValue>", escape(value)))
                    .collect();
                format!("<saml:Attribute Name=\"{}\" NameFormat=\"urn:oasis:names:tc:SAML:2.0:attrname-format:basic\">{values}</saml:Attribute>", escape(name))
            })
            .collect();
        let assertion = format!(
            "<saml:Assertion xmlns:saml=\"{ASSERTION}\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" \
             xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" ID=\"{id}\" Version=\"2.0\" IssueInstant=\"{now}\">\
             <saml:Issuer>{issuer}</saml:Issuer><saml:Subject><saml:NameID Format=\"{format}\">{name}</saml:NameID>\
             <saml:SubjectConfirmation Method=\"urn:oasis:names:tc:SAML:2.0:cm:bearer\"><saml:SubjectConfirmationData\
             {answered} NotOnOrAfter=\"{until}\" Recipient=\"{acs}\"/></saml:SubjectConfirmation></saml:Subject>\
             <saml:Conditions NotBefore=\"{before}\" NotOnOrAfter=\"{until}\"><saml:AudienceRestriction>\
             <saml:Audience>{audience}</saml:Audience></saml:AudienceRestriction></saml:Conditions>\
             <saml:AuthnStatement AuthnInstant=\"{now}\" SessionIndex=\"_session_{id}\"><saml:AuthnContext>\
             <saml:AuthnContextClassRef>urn:oasis:names:tc:SAML:2.0:ac:classes:PasswordProtectedTransport</saml:AuthnContextClassRef>\
             </saml:AuthnContext></saml:AuthnStatement><saml:AttributeStatement>{attributes}</saml:AttributeStatement></saml:Assertion>",
            now = instant(said.now),
            before = instant(said.now - 60),
            until = instant(said.now + 300),
            format = escape(&said.name_id_format),
            name = escape(&said.name_id),
            acs = escape(&said.acs),
            audience = escape(&said.audience),
            issuer = escape(&issuer),
        );
        if said.sign_assertion { self.signed(&assertion, id, &["xs"]) } else { assertion }
    }

    /// A response, as the browser posts it : in Base64.
    pub(crate) fn response(&self, said: &Said) -> String {
        STANDARD.encode(self.response_xml(said))
    }

    /// A response, as XML.
    pub(crate) fn response_xml(&self, said: &Said) -> String {
        let id = format!("_r{}", uuid::Uuid::new_v4().simple());
        let assertion = self.assertion(said, &format!("_a{}", uuid::Uuid::new_v4().simple()));
        let answered = said.in_response_to.as_ref().map_or_else(String::new, |id| format!(" InResponseTo=\"{id}\""));
        let response = format!(
            "<samlp:Response xmlns:samlp=\"{PROTOCOL}\" xmlns:saml=\"{ASSERTION}\" ID=\"{id}\" Version=\"2.0\" \
             IssueInstant=\"{now}\" Destination=\"{acs}\"{answered}><saml:Issuer>{issuer}</saml:Issuer>\
             <samlp:Status><samlp:StatusCode Value=\"urn:oasis:names:tc:SAML:2.0:status:Success\"/></samlp:Status>\
             {assertion}</samlp:Response>",
            now = instant(said.now),
            acs = escape(&said.acs),
            issuer = escape(&self.entity_id),
        );
        if said.sign_response { self.signed(&response, &id, &[]) } else { response }
    }
}

/// A key of a service provider : itself (PKCS#8), and its public half (PKCS#1).
pub(crate) fn service_key() -> (Vec<u8>, Vec<u8>) {
    use ring::signature::KeyPair as _;
    let pem = include_str!("../supabase/testdata/service_key.pem");
    let text: String = pem.lines().filter(|line| !line.starts_with("-----")).collect();
    let der = STANDARD.decode(text).expect("Base64");
    let pair = ring::signature::RsaKeyPair::from_pkcs8(&der).expect("a key");
    (der, pair.public_key().as_ref().to_vec())
}

/// An assertion only the owner of a key can read : AES of 128 bits in GCM, its key wrapped with RSA-OAEP.
pub(crate) fn encrypted(assertion: &str, public: &[u8]) -> String {
    use ring::aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
    let (key, nonce) = ([5_u8; 16], [6_u8; 12]);
    let sealing = LessSafeKey::new(UnboundKey::new(&AES_128_GCM, &key).expect("a key"));
    let mut body = assertion.as_bytes().to_vec();
    sealing.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut body).expect("sealed");
    let body = STANDARD.encode([&nonce[..], &body[..]].concat());
    let wrapped = STANDARD.encode(am_crypto::saml_key::wrap(public, &key).expect("wrapped"));
    let xenc = "http://www.w3.org/2001/04/xmlenc#";
    format!(
        "<saml:EncryptedAssertion><xenc:EncryptedData xmlns:xenc=\"{xenc}\"><xenc:EncryptionMethod \
         Algorithm=\"http://www.w3.org/2009/xmlenc11#aes128-gcm\"/><ds:KeyInfo xmlns:ds=\"{DSIG}\"><xenc:EncryptedKey>\
         <xenc:EncryptionMethod Algorithm=\"{xenc}rsa-oaep-mgf1p\"/><xenc:CipherData><xenc:CipherValue>{wrapped}</xenc:CipherValue>\
         </xenc:CipherData></xenc:EncryptedKey></ds:KeyInfo><xenc:CipherData><xenc:CipherValue>{body}</xenc:CipherValue>\
         </xenc:CipherData></xenc:EncryptedData></saml:EncryptedAssertion>"
    )
}
