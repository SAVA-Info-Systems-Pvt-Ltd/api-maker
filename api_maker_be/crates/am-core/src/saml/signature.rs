//! XML signatures (XML-DSig), checked as SAML signs : one enveloped signature over the element whose id its reference
//! names, made canonical, its digest SHA-256 (384, 512) and its signature RSA or ECDSA, by a certificate the identity
//! provider published. What the signature says of its own key (`KeyInfo`) is never trusted. SHA-1 is refused.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use sha2::Digest as _;

use super::xml::{Canonical, Element, canonical};

/// The namespace of XML signatures.
pub const DSIG: &str = "http://www.w3.org/2000/09/xmldsig#";
/// Exclusive XML Canonicalization 1.0.
pub const EXCLUSIVE: &str = "http://www.w3.org/2001/10/xml-exc-c14n#";
/// Canonical XML 1.0.
pub const INCLUSIVE: &str = "http://www.w3.org/TR/2001/REC-xml-c14n-20010315";
/// The enveloped signature transform.
pub const ENVELOPED: &str = "http://www.w3.org/2000/09/xmldsig#enveloped-signature";
/// RSA with SHA-1.
pub const RSA_SHA1: &str = "http://www.w3.org/2000/09/xmldsig#rsa-sha1";
/// RSA with SHA-256.
pub const RSA_SHA256: &str = "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256";
/// SHA-256.
pub const SHA256: &str = "http://www.w3.org/2001/04/xmlenc#sha256";

/// Why a signature was not taken.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the signature is invalid: {0}")]
pub struct Refused(pub String);

fn refused(why: impl Into<String>) -> Refused {
    Refused(why.into())
}

/// The canonical method an element (`CanonicalizationMethod`, `Transform`) names : its prefixes for the exclusive
/// one.
fn method_of(element: &Element) -> Option<Canonical> {
    match element.attribute("Algorithm")? {
        EXCLUSIVE => {
            let prefixes = element
                .child(EXCLUSIVE, "InclusiveNamespaces")
                .and_then(|listed| listed.attribute("PrefixList"))
                .map(|list| list.split_whitespace().map(str::to_owned).collect())
                .unwrap_or_default();
            Some(Canonical::Exclusive(prefixes))
        }
        INCLUSIVE => Some(Canonical::Inclusive),
        _ => None,
    }
}

/// A text of Base64 which may be written over several lines.
fn base64_of(text: &str) -> Option<Vec<u8>> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    STANDARD.decode(compact).ok()
}

/// The id of an element (`ID`, as SAML names it ; `Id`, `id`).
#[must_use]
pub fn id_of(element: &Element) -> Option<&str> {
    element.attribute("ID").or_else(|| element.attribute("Id")).or_else(|| element.attribute("id"))
}

/// The public key of a certificate (DER) : its algorithm (`rsa`, `p256`, `p384`) and its bits.
fn key_of(certificate: &[u8]) -> Option<(&'static str, Vec<u8>)> {
    let (_, parsed) = x509_parser::parse_x509_certificate(certificate).ok()?;
    let key = parsed.public_key();
    let bits = key.subject_public_key.data.to_vec();
    match key.algorithm.algorithm.to_id_string().as_str() {
        "1.2.840.113549.1.1.1" => Some(("rsa", bits)),
        "1.2.840.10045.2.1" => {
            let curve = key.algorithm.parameters.as_ref().and_then(|parameters| parameters.as_oid().ok())?;
            match curve.to_id_string().as_str() {
                "1.2.840.10045.3.1.7" => Some(("p256", bits)),
                "1.3.132.0.34" => Some(("p384", bits)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether a certificate signed `signed` with a signature method.
fn certificate_signed(certificate: &[u8], method: &str, signed: &[u8], signature: &[u8]) -> bool {
    use ring::signature::{
        ECDSA_P256_SHA256_FIXED, ECDSA_P384_SHA384_FIXED, RSA_PKCS1_2048_8192_SHA1_FOR_LEGACY_USE_ONLY,
        RSA_PKCS1_2048_8192_SHA256, RSA_PKCS1_2048_8192_SHA384, RSA_PKCS1_2048_8192_SHA512, UnparsedPublicKey,
    };
    let Some((kind, bits)) = key_of(certificate) else { return false };
    let parameters: &dyn ring::signature::VerificationAlgorithm = match (kind, method) {
        // (Asked for only where the project takes it.)
        ("rsa", RSA_SHA1) => &RSA_PKCS1_2048_8192_SHA1_FOR_LEGACY_USE_ONLY,
        ("rsa", RSA_SHA256) => &RSA_PKCS1_2048_8192_SHA256,
        ("rsa", "http://www.w3.org/2001/04/xmldsig-more#rsa-sha384") => &RSA_PKCS1_2048_8192_SHA384,
        ("rsa", "http://www.w3.org/2001/04/xmldsig-more#rsa-sha512") => &RSA_PKCS1_2048_8192_SHA512,
        ("p256", "http://www.w3.org/2001/04/xmldsig-more#ecdsa-sha256") => &ECDSA_P256_SHA256_FIXED,
        ("p384", "http://www.w3.org/2001/04/xmldsig-more#ecdsa-sha384") => &ECDSA_P384_SHA384_FIXED,
        _ => return false,
    };
    UnparsedPublicKey::new(parameters, &bits).verify(signed, signature).is_ok()
}

/// The digest of bytes by a digest method ; `None` for one which is not taken.
fn digest(method: &str, bytes: &[u8], takes_sha1: bool) -> Option<Vec<u8>> {
    match method {
        "http://www.w3.org/2000/09/xmldsig#sha1" if takes_sha1 => Some(sha1::Sha1::digest(bytes).to_vec()),
        SHA256 => Some(sha2::Sha256::digest(bytes).to_vec()),
        "http://www.w3.org/2001/04/xmldsig-more#sha384" => Some(sha2::Sha384::digest(bytes).to_vec()),
        "http://www.w3.org/2001/04/xmlenc#sha512" => Some(sha2::Sha512::digest(bytes).to_vec()),
        _ => None,
    }
}

/// Checks a signature (`ds:Signature`) over `signed`, which holds it : its one reference names `signed` by its id,
/// the digest is the one of `signed` without the signature, and one of the certificates signed what it signs.
/// `takes_sha1` : one made with SHA-1 is taken too.
///
/// # Errors
///
/// [`Refused`] says why.
pub fn verify(
    signature: &Element,
    signed: &Element,
    certificates: &[Vec<u8>],
    takes_sha1: bool,
) -> Result<(), Refused> {
    if !signed.elements().any(|child| std::ptr::eq(child, signature)) {
        return Err(refused("the signature is not inside what it signs"));
    }
    let info = signature.child(DSIG, "SignedInfo").ok_or_else(|| refused("no SignedInfo"))?;
    let info_method = info
        .child(DSIG, "CanonicalizationMethod")
        .and_then(method_of)
        .ok_or_else(|| refused("a canonicalization method which is not taken"))?;
    let signature_method = info
        .child(DSIG, "SignatureMethod")
        .and_then(|method| method.attribute("Algorithm"))
        .ok_or_else(|| refused("no signature method"))?;
    if signature_method == RSA_SHA1 && !takes_sha1 {
        return Err(refused(
            "it was made with SHA-1, which is not safe any more : set the provider to SHA-256, or `allow_sha1` on",
        ));
    }
    let references: Vec<&Element> = info.children_named(DSIG, "Reference").collect();
    let [reference] = references[..] else { return Err(refused("not one reference")) };
    let id = id_of(signed).ok_or_else(|| refused("what is signed has no id"))?;
    if reference.attribute("URI") != Some(&format!("#{id}")) {
        return Err(refused("the reference names another element"));
    }
    let mut enveloped = false;
    let mut method = Canonical::Inclusive;
    if let Some(transforms) = reference.child(DSIG, "Transforms") {
        for transform in transforms.children_named(DSIG, "Transform") {
            match transform.attribute("Algorithm") {
                Some(ENVELOPED) => enveloped = true,
                _ => method = method_of(transform).ok_or_else(|| refused("a transform which is not taken"))?,
            }
        }
    }
    let digest_method = reference
        .child(DSIG, "DigestMethod")
        .and_then(|method| method.attribute("Algorithm"))
        .ok_or_else(|| refused("no digest method"))?;
    let expected = reference
        .child(DSIG, "DigestValue")
        .and_then(|value| base64_of(&value.text()))
        .ok_or_else(|| refused("no digest"))?;
    let bytes = canonical(signed, &method, if enveloped { Some(signature) } else { None });
    let computed = digest(digest_method, bytes.as_bytes(), takes_sha1)
        .ok_or_else(|| refused(format!("the digest method {digest_method} is not taken")))?;
    if !am_crypto::hash::same_secret(&computed, &expected) {
        return Err(refused("the digest is not the one of the document"));
    }
    let value = signature
        .child(DSIG, "SignatureValue")
        .and_then(|value| base64_of(&value.text()))
        .ok_or_else(|| refused("no signature value"))?;
    let signed_info = canonical(info, &info_method, None);
    if certificates
        .iter()
        .any(|certificate| certificate_signed(certificate, signature_method, signed_info.as_bytes(), &value))
    {
        Ok(())
    } else {
        Err(refused(format!("no certificate of the provider signed it ({signature_method})")))
    }
}
