//! SAML 2.0, as a service provider (the Web Browser SSO profile) : what an identity provider's metadata says, the
//! request the browser takes to it (HTTP-Redirect binding, signed when the service provider has a key), the response it
//! posts back (HTTP-POST binding) checked whole, and the metadata of the service provider.
//!
//! Generic : Supabase's Auth signs users in with it (`/sso`) ; any sign-in of API Maker can. A response is taken only
//! when the identity provider signed it, or signed its assertion, with a certificate of its metadata ; when it is for
//! this service provider (its audience, its recipient, its destination), in answer to its request, and in time. Its
//! ids are unique, and what is read is what was signed : a document wrapped around a signed one is refused.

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
    let entity_id = entity.attribute("entityID").filter(|id| !id.is_empty()).ok_or_else(|| refused("no entityID"))?;
    let descriptor =
        entity.child(METADATA, "IDPSSODescriptor").ok_or_else(|| refused("the metadata names no identity provider"))?;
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
    })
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

/// Where the browser goes with a request (HTTP-Redirect binding) : the request deflated and in Base64, the relay
/// state, and with a key, the signature of those (RSA-SHA256).
///
/// # Errors
///
/// When the request could not be deflated, or signed.
pub fn redirect_url(
    destination: &str,
    request: &str,
    relay_state: &str,
    key: Option<&ring::signature::RsaKeyPair>,
) -> Result<String, Refused> {
    use std::io::Write as _;
    let mut deflater = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    deflater.write_all(request.as_bytes()).map_err(|error| refused(error.to_string()))?;
    let deflated = deflater.finish().map_err(|error| refused(error.to_string()))?;
    let mut query = format!("SAMLRequest={}", query_escape(&STANDARD.encode(deflated)));
    if !relay_state.is_empty() {
        query.push_str(&format!("&RelayState={}", query_escape(relay_state)));
    }
    if let Some(key) = key {
        query.push_str(&format!("&SigAlg={}", query_escape(signature::RSA_SHA256)));
        let mut signed = vec![0_u8; key.public().modulus_len()];
        key.sign(&ring::signature::RSA_PKCS1_SHA256, &ring::rand::SystemRandom::new(), query.as_bytes(), &mut signed)
            .map_err(|_| refused("the request could not be signed"))?;
        query.push_str(&format!("&Signature={}", query_escape(&STANDARD.encode(signed))));
    }
    let joiner = if destination.contains('?') { '&' } else { '?' };
    Ok(format!("{destination}{joiner}{query}"))
}

/// The metadata of a service provider : its entity id, where responses are posted, the certificate it signs requests
/// with, when it has one.
#[must_use]
pub fn service_provider_metadata(entity_id: &str, acs: &str, certificate: Option<&[u8]>, valid_until: i64) -> String {
    let key = certificate.map_or_else(String::new, |der| {
        format!(
            "<KeyDescriptor use=\"signing\"><KeyInfo xmlns=\"{}\"><X509Data><X509Certificate>{}</X509Certificate>\
             </X509Data></KeyInfo></KeyDescriptor>",
            signature::DSIG,
            STANDARD.encode(der)
        )
    });
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<EntityDescriptor xmlns=\"{METADATA}\" validUntil=\"{until}\" \
         entityID=\"{entity}\"><SPSSODescriptor validUntil=\"{until}\" protocolSupportEnumeration=\"{PROTOCOL}\" \
         AuthnRequestsSigned=\"{signed}\" WantAssertionsSigned=\"true\">{key}<NameIDFormat>{PERSISTENT}</NameIDFormat>\
         <AssertionConsumerService Binding=\"{POST_BINDING}\" Location=\"{acs}\" index=\"1\"/></SPSSODescriptor>\
         </EntityDescriptor>\n",
        until = instant(valid_until),
        entity = escape(entity_id),
        signed = certificate.is_some(),
        acs = escape(acs),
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
}

impl Assertion {
    /// The values of an attribute by its name or its friendly name.
    #[must_use]
    pub fn values(&self, name: &str) -> Option<&[String]> {
        self.attributes
            .iter()
            .find(|attribute| {
                (attribute.name == name || attribute.friendly_name == name) && !attribute.values.is_empty()
            })
            .map(|attribute| attribute.values.as_slice())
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
    /// The id of the request it answers ; none : a response the provider sent unasked.
    pub request_id: Option<&'a str>,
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
    let answered = response.attribute("InResponseTo");
    match (expected.request_id, answered) {
        (Some(asked), Some(answered)) if asked == answered => {}
        (Some(_), _) => return Err(refused("the response answers another request")),
        (None, Some(_)) => return Err(refused("the response answers a request this service provider did not make")),
        (None, None) => {}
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
    if response.child(ASSERTION, "EncryptedAssertion").is_some() {
        return Err(refused("encrypted assertions are not taken : turn assertion encryption off at the provider"));
    }
    let assertions: Vec<&Element> = response.children_named(ASSERTION, "Assertion").collect();
    let [assertion] = assertions[..] else { return Err(refused("not one assertion")) };
    let certificates = &expected.provider.certificates;
    let mut signed = false;
    if let Some(found) = response.child(signature::DSIG, "Signature") {
        signature::verify(found, &response, certificates).map_err(|error| refused(error.to_string()))?;
        signed = true;
    }
    if let Some(found) = assertion.child(signature::DSIG, "Signature") {
        signature::verify(found, assertion, certificates).map_err(|error| refused(error.to_string()))?;
        signed = true;
    }
    if !signed {
        return Err(refused("neither the response nor its assertion is signed"));
    }
    let issuer = issuer_of(assertion).unwrap_or_default();
    if issuer != expected.provider.entity_id {
        return Err(refused(format!("the assertion is of another issuer ({issuer})")));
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
        if data.attribute("Recipient").is_some_and(|recipient| recipient != expected.acs) {
            continue;
        }
        if data.attribute("NotOnOrAfter").and_then(seconds_of).is_some_and(|until| until + SKEW <= now) {
            continue;
        }
        if data.attribute("NotBefore").and_then(seconds_of).is_some_and(|from| from - SKEW > now) {
            continue;
        }
        if let Some(asked) = expected.request_id
            && data.attribute("InResponseTo").is_some_and(|answered| answered != asked)
        {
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
    let session_index = assertion
        .child(ASSERTION, "AuthnStatement")
        .and_then(|statement| statement.attribute("SessionIndex"))
        .map(str::to_owned);
    Ok(Assertion {
        issuer,
        name_id: name.map(|name| name.text().trim().to_owned()).unwrap_or_default(),
        name_id_format: name.and_then(|name| name.attribute("Format")).unwrap_or_default().to_owned(),
        attributes,
        session_index,
    })
}

#[cfg(test)]
pub(crate) mod testing;

#[cfg(test)]
mod tests;
