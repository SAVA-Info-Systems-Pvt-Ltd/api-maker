//! SAML 2.0, as a service provider (the Web Browser SSO profile) : what an identity provider's metadata says, the
//! request the browser takes to it (HTTP-Redirect binding, signed when the service provider has a key), the response it
//! posts back (HTTP-POST binding) checked whole, and the metadata of the service provider.
//!
//! Generic : Supabase's Auth signs users in with it (`/sso`) ; any sign-in of API Maker can. A response is taken only
//! when the identity provider signed it, or signed its assertion, with a certificate of its metadata ; when it is for
//! this service provider (its audience, its recipient, its destination), in answer to its request, and in time. Its
//! ids are unique, and what is read is what was signed : a document wrapped around a signed one is refused. An
//! assertion may be encrypted for the service provider ([`encryption`]).

mod encryption;
pub mod signature;
pub mod xml;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use xml::Element;

/// The namespace of metadata.
pub const METADATA: &str = "urn:oasis:names:tc:SAML:2.0:metadata";
/// The namespace of the protocol.
pub const PROTOCOL: &str = "urn:oasis:names:tc:SAML:2.0:protocol";
/// The namespace of assertions.
pub const ASSERTION: &str = "urn:oasis:names:tc:SAML:2.0:assertion";
/// The HTTP-Redirect binding.
pub const REDIRECT_BINDING: &str = "urn:oasis:names:tc:SAML:2.0:bindings:HTTP-Redirect";
/// The HTTP-POST binding.
pub const POST_BINDING: &str = "urn:oasis:names:tc:SAML:2.0:bindings:HTTP-POST";
/// A name id which stays the same for a user.
pub const PERSISTENT: &str = "urn:oasis:names:tc:SAML:2.0:nameid-format:persistent";
/// A name id which is an email.
pub const EMAIL_ADDRESS: &str = "urn:oasis:names:tc:SAML:1.1:nameid-format:emailAddress";
/// A name id for one session.
pub const TRANSIENT: &str = "urn:oasis:names:tc:SAML:2.0:nameid-format:transient";
/// A name id of no format said.
pub const UNSPECIFIED: &str = "urn:oasis:names:tc:SAML:1.1:nameid-format:unspecified";
const SUCCESS: &str = "urn:oasis:names:tc:SAML:2.0:status:Success";
const BEARER: &str = "urn:oasis:names:tc:SAML:2.0:cm:bearer";
/// How much the clocks may differ, in seconds.
const SKEW: i64 = 180;
/// How long after it was made a response may arrive, in seconds.
const ON_ITS_WAY: i64 = 90;

/// What the metadata of an identity provider says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentityProvider {
    /// Its entity id.
    pub entity_id: String,
    /// Where the browser takes a request by the HTTP-Redirect binding.
    pub redirect_location: Option<String>,
    /// Where the browser posts a request (HTTP-POST binding).
    pub post_location: Option<String>,
    /// The certificates it signs with (DER).
    pub certificates: Vec<Vec<u8>>,
    /// It wants signed requests.
    pub wants_signed_requests: bool,
    /// Until when the metadata is good (`validUntil`), in seconds.
    pub valid_until: Option<i64>,
    /// How long it may be kept (`cacheDuration`), in seconds.
    pub kept_for: Option<i64>,
}

/// Why a document of SAML was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Refused(pub String);

fn refused(why: impl Into<String>) -> Refused {
    Refused(why.into())
}

/// Reads the metadata of an identity provider (an `EntityDescriptor`, or an `EntitiesDescriptor` with one identity
/// provider).
///
/// # Errors
///
/// Metadata which is no XML, names no identity provider, no place to send a request, or no certificate.
pub fn identity_provider(metadata: &str) -> Result<IdentityProvider, Refused> {
    let root = xml::parse(metadata).map_err(|error| refused(error.to_string()))?;
    let entity = if root.is(METADATA, "EntityDescriptor") {
        &root
    } else if root.is(METADATA, "EntitiesDescriptor") {
        root.children_named(METADATA, "EntityDescriptor")
            .find(|entity| entity.child(METADATA, "IDPSSODescriptor").is_some())
            .ok_or_else(|| refused("the metadata names no identity provider"))?
    } else {
        return Err(refused("the metadata has no EntityDescriptor"));
    };
    let entity_id = entity.attribute("entityID").filter(|id| !id.is_empty());
    let entity_id = entity_id.ok_or_else(|| refused("SAML Metadata does not contain an EntityID"))?;
    let mut descriptors = entity.children_named(METADATA, "IDPSSODescriptor");
    let descriptor =
        descriptors.next().ok_or_else(|| refused("SAML Metadata does not contain any IDPSSODescriptor"))?;
    if descriptors.next().is_some() {
        return Err(refused("SAML Metadata contains multiple IDPSSODescriptors"));
    }
    let mut certificates = Vec::new();
    for key in descriptor.children_named(METADATA, "KeyDescriptor") {
        if key.attribute("use").is_some_and(|purpose| purpose != "signing") {
            continue;
        }
        for data in key.descendants().into_iter().filter(|element| element.is(signature::DSIG, "X509Certificate")) {
            let compact: String = data.text().chars().filter(|c| !c.is_whitespace()).collect();
            let der = STANDARD.decode(compact).map_err(|_| refused("a certificate is not Base64"))?;
            x509_parser::parse_x509_certificate(&der).map_err(|_| refused("a certificate cannot be read"))?;
            certificates.push(der);
        }
    }
    if certificates.is_empty() {
        return Err(refused("the metadata has no signing certificate"));
    }
    let location = |binding: &str| {
        descriptor
            .children_named(METADATA, "SingleSignOnService")
            .find(|service| service.attribute("Binding") == Some(binding))
            .and_then(|service| service.attribute("Location"))
            .map(str::to_owned)
    };
    let redirect_location = location(REDIRECT_BINDING);
    let post_location = location(POST_BINDING);
    if redirect_location.is_none() && post_location.is_none() {
        return Err(refused("the metadata has no SingleSignOnService"));
    }
    Ok(IdentityProvider {
        entity_id: entity_id.to_owned(),
        redirect_location,
        post_location,
        certificates,
        wants_signed_requests: descriptor.attribute("WantAuthnRequestsSigned") == Some("true"),
        valid_until: entity.attribute("validUntil").and_then(seconds_of),
        kept_for: entity.attribute("cacheDuration").and_then(duration_of),
    })
}

/// The seconds of a duration as XML writes one (`PT1H`, `P7D`) ; a month is 30 days, a year 365.
fn duration_of(text: &str) -> Option<i64> {
    let (mut rest, mut seconds, mut in_time) = (text.trim().strip_prefix('P')?, 0.0, false);
    if rest.is_empty() {
        return None;
    }
    while !rest.is_empty() {
        if let Some(time) = rest.strip_prefix('T') {
            (rest, in_time) = (time, true);
            continue;
        }
        let end = rest.find(|letter: char| !letter.is_ascii_digit() && letter != '.')?;
        let each = match (&rest[end..=end], in_time) {
            ("Y", false) => 365.0 * 86400.0,
            ("M", false) => 30.0 * 86400.0,
            ("W", false) => 7.0 * 86400.0,
            ("D", false) => 86400.0,
            ("H", true) => 3600.0,
            ("M", true) => 60.0,
            ("S", true) => 1.0,
            _ => return None,
        };
        seconds += rest[..end].parse::<f64>().ok()? * each;
        rest = &rest[end + 1..];
    }
    Some(seconds as i64)
}

/// A text for an attribute value or text of XML.
#[must_use]
pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// A time as SAML writes it (`2024-01-01T00:00:00Z`).
#[must_use]
pub fn instant(seconds: i64) -> String {
    chrono::DateTime::from_timestamp(seconds, 0).unwrap_or_default().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn seconds_of(text: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(text.trim()).ok().map(|time| time.timestamp())
}

/// The request of a service provider (`AuthnRequest`) : who it is, where the response goes, the format of name id
/// it asks for.
#[must_use]
pub fn authn_request(
    entity_id: &str,
    acs: &str,
    destination: &str,
    id: &str,
    now: i64,
    name_id_format: Option<&str>,
) -> String {
    format!(
        "<samlp:AuthnRequest xmlns:saml=\"{ASSERTION}\" xmlns:samlp=\"{PROTOCOL}\" ID=\"{}\" Version=\"2.0\" \
         IssueInstant=\"{}\" Destination=\"{}\" AssertionConsumerServiceURL=\"{}\" ProtocolBinding=\"{POST_BINDING}\">\
         <saml:Issuer Format=\"urn:oasis:names:tc:SAML:2.0:nameid-format:entity\">{}</saml:Issuer>\
         <samlp:NameIDPolicy Format=\"{}\" AllowCreate=\"true\"/></samlp:AuthnRequest>",
        escape(id),
        instant(now),
        escape(destination),
        escape(acs),
        escape(entity_id),
        escape(name_id_format.unwrap_or(PERSISTENT)),
    )
}

/// A value of a query, as SAML's redirect binding writes it.
fn query_escape(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

/// What signs a request.
#[derive(Debug, Clone, Copy)]
pub enum Signer<'a> {
    /// RSA with SHA-256.
    Sha256(&'a ring::signature::RsaKeyPair),
    /// RSA with SHA-1, for an identity provider which takes nothing else.
    Sha1(&'a am_crypto::saml_key::SamlKey),
}

impl Signer<'_> {
    fn algorithm(self) -> &'static str {
        match self {
            Self::Sha256(_) => signature::RSA_SHA256,
            Self::Sha1(_) => signature::RSA_SHA1,
        }
    }

    fn sign(self, message: &[u8]) -> Option<Vec<u8>> {
        match self {
            Self::Sha256(key) => {
                let mut signed = vec![0_u8; key.public().modulus_len()];
                let random = ring::rand::SystemRandom::new();
                key.sign(&ring::signature::RSA_PKCS1_SHA256, &random, message, &mut signed).ok()?;
                Some(signed)
            }
            Self::Sha1(key) => key.sign_sha1(message),
        }
    }
}

/// Where the browser goes with a request (HTTP-Redirect binding) : the request deflated and in Base64, the relay
/// state, and with a key, the signature of those.
///
/// # Errors
///
/// When the request could not be deflated, or signed.
pub fn redirect_url(
    destination: &str,
    request: &str,
    relay_state: &str,
    signer: Option<Signer<'_>>,
) -> Result<String, Refused> {
    use std::io::Write as _;
    let mut deflater = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    deflater.write_all(request.as_bytes()).map_err(|error| refused(error.to_string()))?;
    let deflated = deflater.finish().map_err(|error| refused(error.to_string()))?;
    let mut query = format!("SAMLRequest={}", query_escape(&STANDARD.encode(deflated)));
    if !relay_state.is_empty() {
        query.push_str(&format!("&RelayState={}", query_escape(relay_state)));
    }
    if let Some(signer) = signer {
        query.push_str(&format!("&SigAlg={}", query_escape(signer.algorithm())));
        let signed = signer.sign(query.as_bytes()).ok_or_else(|| refused("the request could not be signed"))?;
        query.push_str(&format!("&Signature={}", query_escape(&STANDARD.encode(signed))));
    }
    let joiner = if destination.contains('?') { '&' } else { '?' };
    Ok(format!("{destination}{joiner}{query}"))
}

/// A service provider, as its metadata names it.
#[derive(Debug, Clone)]
pub struct ServiceProvider<'a> {
    /// Its entity id.
    pub entity_id: &'a str,
    /// Where responses are posted.
    pub acs: &'a str,
    /// Where a sign-out goes.
    pub slo: &'a str,
    /// The certificate it signs requests with, when it has one.
    pub certificate: Option<&'a [u8]>,
    /// The one it will sign with next.
    pub next: Option<&'a [u8]>,
    /// It takes encrypted assertions.
    pub decrypts: bool,
    /// Until when this is good, in seconds : the document, and what it says of the service.
    pub valid_until: (i64, i64),
}

/// The metadata of a service provider, as GoTrue writes it.
#[must_use]
pub fn service_provider_metadata(service: &ServiceProvider<'_>) -> String {
    let dsig = signature::DSIG;
    let key = |der: &[u8], usage: &str, methods: &str| {
        let certificate = STANDARD.encode(der);
        format!(
            "<KeyDescriptor use=\"{usage}\"><KeyInfo xmlns=\"{dsig}\"><X509Data xmlns=\"{dsig}\"><X509Certificate xmlns=\"{dsig}\">\
             {certificate}</X509Certificate></X509Data></KeyInfo>{methods}</KeyDescriptor>"
        )
    };
    let methods: String = ["aes128-cbc", "aes192-cbc", "aes256-cbc", "rsa-oaep-mgf1p"]
        .map(|name| {
            format!("<EncryptionMethod Algorithm=\"http://www.w3.org/2001/04/xmlenc#{name}\"></EncryptionMethod>")
        })
        .concat();
    let mut keys = String::new();
    if let Some(der) = service.certificate {
        if service.decrypts {
            keys.push_str(&key(der, "encryption", &methods));
        }
        keys.push_str(&key(der, "signing", ""));
    }
    if let Some(der) = service.next {
        keys.push_str(&key(der, "signing", ""));
        if service.decrypts {
            keys.push_str(&key(der, "encryption", ""));
        }
    }
    format!(
        "<EntityDescriptor xmlns=\"{METADATA}\" validUntil=\"{until}\"{kept} entityID=\"{entity}\"><SPSSODescriptor \
         xmlns=\"{METADATA}\" validUntil=\"{service_until}\" protocolSupportEnumeration=\"{PROTOCOL}\" \
         WantAssertionsSigned=\"true\">{keys}<SingleLogoutService Binding=\"{POST_BINDING}\" Location=\"{slo}\" \
         ResponseLocation=\"{slo}\"></SingleLogoutService><NameIDFormat>{EMAIL_ADDRESS}</NameIDFormat>\
         <NameIDFormat>{PERSISTENT}</NameIDFormat><AssertionConsumerService Binding=\"{POST_BINDING}\" Location=\"{acs}\" \
         index=\"1\"></AssertionConsumerService></SPSSODescriptor></EntityDescriptor>",
        until = instant(service.valid_until.0),
        service_until = instant(service.valid_until.1),
        kept = if service.next.is_some() { " cacheDuration=\"PT1H\"" } else { "" },
        entity = escape(service.entity_id),
        slo = escape(service.slo),
        acs = escape(service.acs),
    )
}

/// An attribute of an assertion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SamlAttribute {
    /// `Name`.
    pub name: String,
    /// `FriendlyName`.
    pub friendly_name: String,
    /// Its values.
    pub values: Vec<String>,
}

/// What an assertion says of the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assertion {
    /// Its issuer : the identity provider.
    pub issuer: String,
    /// The name id of the user.
    pub name_id: String,
    /// Its format.
    pub name_id_format: String,
    /// Its attributes.
    pub attributes: Vec<SamlAttribute>,
    /// The session at the identity provider.
    pub session_index: Option<String>,
    /// When it ends there (`SessionNotOnOrAfter`), in seconds.
    pub session_ends: Option<i64>,
}

impl Assertion {
    /// The values of every attribute of a name or a friendly name, whatever the size of its letters.
    pub fn values<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        let is_it = move |attribute: &&SamlAttribute| {
            attribute.name.eq_ignore_ascii_case(name) || attribute.friendly_name.eq_ignore_ascii_case(name)
        };
        self.attributes.iter().filter(is_it).flat_map(|attribute| attribute.values.iter().map(String::as_str))
    }
}

/// What a response must be.
#[derive(Debug, Clone)]
pub struct Expected<'a> {
    /// The entity id of the service provider : the audience.
    pub entity_id: &'a str,
    /// Where responses are posted : the destination and the recipient.
    pub acs: &'a str,
    /// The identity provider.
    pub provider: &'a IdentityProvider,
    /// The id of the request it answers ; none : a response the provider sent unasked, whatever request it names.
    pub request_id: Option<&'a str>,
    /// The keys an encrypted assertion may be written for ; none : none is taken.
    pub keys: &'a [&'a am_crypto::saml_key::SamlKey],
    /// A response signed with SHA-1 is taken.
    pub takes_sha1: bool,
    /// Now, in seconds.
    pub now: i64,
}

/// The issuer a response or an assertion names.
fn issuer_of(element: &Element) -> Option<String> {
    element.child(ASSERTION, "Issuer").map(|issuer| issuer.text().trim().to_owned())
}

/// Reads a response posted by the browser (`SAMLResponse`, Base64) and checks it whole : its signature, its status, its
/// issuer, its audience, its recipient, its times, the request it answers.
///
/// # Errors
///
/// [`Refused`] says why.
pub fn read_response(encoded: &str, expected: &Expected<'_>) -> Result<Assertion, Refused> {
    let compact: String = encoded.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = STANDARD.decode(compact).map_err(|_| refused("SAMLResponse is not Base64"))?;
    let text = String::from_utf8(bytes).map_err(|_| refused("SAMLResponse is not UTF-8"))?;
    let response = xml::parse(&text).map_err(|error| refused(error.to_string()))?;
    if !response.is(PROTOCOL, "Response") {
        return Err(refused("not a SAML Response"));
    }
    // Every id once : a signature names one element only.
    let mut seen = std::collections::BTreeSet::new();
    for element in response.descendants() {
        if let Some(id) = signature::id_of(element)
            && !seen.insert(id.to_owned())
        {
            return Err(refused("an id is used twice"));
        }
    }
    if let Some(destination) = response.attribute("Destination")
        && destination != expected.acs
    {
        return Err(refused(format!("the response is for {destination}")));
    }
    let answers = |element: &Element| match expected.request_id {
        Some(asked) => element.attribute("InResponseTo") == Some(asked),
        None => true,
    };
    if !answers(&response) {
        return Err(refused("the response answers another request"));
    }
    let made_long_ago = |element: &Element| {
        element.attribute("IssueInstant").and_then(seconds_of).is_none_or(|made| made + ON_ITS_WAY < expected.now)
    };
    if made_long_ago(&response) {
        return Err(refused("the response was made too long ago"));
    }
    let status = response
        .child(PROTOCOL, "Status")
        .and_then(|status| status.child(PROTOCOL, "StatusCode"))
        .and_then(|code| code.attribute("Value"))
        .unwrap_or_default();
    if status != SUCCESS {
        let message = response
            .child(PROTOCOL, "Status")
            .and_then(|status| status.child(PROTOCOL, "StatusMessage"))
            .map(|message| message.text())
            .unwrap_or_default();
        return Err(refused(format!("the identity provider answered {status} {message}").trim().to_owned()));
    }
    if let Some(issuer) = issuer_of(&response)
        && issuer != expected.provider.entity_id
    {
        return Err(refused(format!("the response is of another issuer ({issuer})")));
    }
    let encrypted: Vec<&Element> = response.children_named(ASSERTION, "EncryptedAssertion").collect();
    let assertions: Vec<&Element> = response.children_named(ASSERTION, "Assertion").collect();
    let opened;
    let assertion = match (&assertions[..], &encrypted[..]) {
        ([assertion], []) => *assertion,
        ([], [_]) if expected.keys.is_empty() => {
            let why = "encrypted assertions are not taken : turn assertion encryption off at the provider, or \
                       `allow_encrypted_assertions` on";
            return Err(refused(why));
        }
        ([], [encrypted]) => {
            opened = encryption::assertion_of(encrypted, expected.keys)?;
            &opened
        }
        _ => return Err(refused("not one assertion")),
    };
    if !assertion.is(ASSERTION, "Assertion") {
        return Err(refused("what was encrypted is no assertion"));
    }
    let certificates = &expected.provider.certificates;
    let mut signed = false;
    if let Some(found) = response.child(signature::DSIG, "Signature") {
        signature::verify(found, &response, certificates, expected.takes_sha1)
            .map_err(|error| refused(error.to_string()))?;
        if response.attribute("Destination").is_none() {
            return Err(refused("the signed response does not say where it goes"));
        }
        signed = true;
    }
    if let Some(found) = assertion.child(signature::DSIG, "Signature") {
        signature::verify(found, assertion, certificates, expected.takes_sha1)
            .map_err(|error| refused(error.to_string()))?;
        signed = true;
    }
    if !signed {
        return Err(refused("neither the response nor its assertion is signed"));
    }
    let issuer = issuer_of(assertion).unwrap_or_default();
    if issuer != expected.provider.entity_id {
        return Err(refused(format!("the assertion is of another issuer ({issuer})")));
    }
    if made_long_ago(assertion) {
        return Err(refused("the assertion was made too long ago"));
    }
    let now = expected.now;
    let subject = assertion.child(ASSERTION, "Subject").ok_or_else(|| refused("the assertion has no subject"))?;
    let name = subject.child(ASSERTION, "NameID");
    let mut confirmed = false;
    for confirmation in subject.children_named(ASSERTION, "SubjectConfirmation") {
        if confirmation.attribute("Method") != Some(BEARER) {
            continue;
        }
        let Some(data) = confirmation.child(ASSERTION, "SubjectConfirmationData") else { continue };
        if data.attribute("Recipient") != Some(expected.acs) {
            continue;
        }
        if data.attribute("NotOnOrAfter").and_then(seconds_of).is_some_and(|until| until + SKEW <= now) {
            continue;
        }
        if data.attribute("NotBefore").and_then(seconds_of).is_some_and(|from| from - SKEW > now) {
            continue;
        }
        if !answers(data) {
            continue;
        }
        confirmed = true;
        break;
    }
    if !confirmed {
        return Err(refused("no bearer confirmation of the subject is for this service provider now"));
    }
    if let Some(conditions) = assertion.child(ASSERTION, "Conditions") {
        if conditions.attribute("NotBefore").and_then(seconds_of).is_some_and(|from| from - SKEW > now) {
            return Err(refused("the assertion is not valid yet"));
        }
        if conditions.attribute("NotOnOrAfter").and_then(seconds_of).is_some_and(|until| until + SKEW <= now) {
            return Err(refused("the assertion has expired"));
        }
        for restriction in conditions.children_named(ASSERTION, "AudienceRestriction") {
            let audiences: Vec<String> = restriction
                .children_named(ASSERTION, "Audience")
                .map(|audience| audience.text().trim().to_owned())
                .collect();
            if !audiences.iter().any(|audience| audience == expected.entity_id) {
                return Err(refused("the assertion is for another audience"));
            }
        }
    }
    let mut attributes = Vec::new();
    for statement in assertion.children_named(ASSERTION, "AttributeStatement") {
        for attribute in statement.children_named(ASSERTION, "Attribute") {
            attributes.push(SamlAttribute {
                name: attribute.attribute("Name").unwrap_or_default().to_owned(),
                friendly_name: attribute.attribute("FriendlyName").unwrap_or_default().to_owned(),
                values: attribute
                    .children_named(ASSERTION, "AttributeValue")
                    .map(|value| value.text().trim().to_owned())
                    .collect(),
            });
        }
    }
    let sessions = || assertion.children_named(ASSERTION, "AuthnStatement");
    let session_index = sessions().find_map(|statement| statement.attribute("SessionIndex")).map(str::to_owned);
    let session_ends = sessions().find_map(|statement| statement.attribute("SessionNotOnOrAfter").and_then(seconds_of));
    Ok(Assertion {
        issuer,
        name_id: name.map(|name| name.text().trim().to_owned()).unwrap_or_default(),
        name_id_format: name.and_then(|name| name.attribute("Format")).unwrap_or_default().to_owned(),
        attributes,
        session_index,
        session_ends,
    })
}

#[cfg(test)]
pub(crate) mod testing;

#[cfg(test)]
mod tests;
