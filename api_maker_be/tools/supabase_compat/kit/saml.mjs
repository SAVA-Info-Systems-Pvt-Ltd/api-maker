// An identity provider of the stories' own (SAML 2.0) : its metadata, and the responses it signs, encrypted when a story asks for it. Every
// element is written in its canonical form at once (exclusive canonicalization : no short tags, each prefix declared where it is used),
// so its text is what is signed.
import { constants, createCipheriv, createHash, createPrivateKey, createPublicKey, publicEncrypt, randomBytes, sign } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { inflateRawSync } from 'node:zlib'

const KEYS = JSON.parse(readFileSync(new URL('saml.json', import.meta.url), 'utf8'))
const ASSERTION = 'xmlns:saml="urn:oasis:names:tc:SAML:2.0:assertion"', PROTOCOL = 'xmlns:samlp="urn:oasis:names:tc:SAML:2.0:protocol"', DSIG = 'xmlns:ds="http://www.w3.org/2000/09/xmldsig#"'
const EXCLUSIVE = 'http://www.w3.org/2001/10/xml-exc-c14n#', BINDINGS = 'urn:oasis:names:tc:SAML:2.0:bindings'
const FORMATS = { email: 'urn:oasis:names:tc:SAML:1.1:nameid-format:emailAddress', persistent: 'urn:oasis:names:tc:SAML:2.0:nameid-format:persistent', transient: 'urn:oasis:names:tc:SAML:2.0:nameid-format:transient', unspecified: 'urn:oasis:names:tc:SAML:1.1:nameid-format:unspecified' }
const escaped = (text) => String(text).replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;')
const instant = (after = 0) => new Date(Date.now() + after * 1000).toISOString().replace(/\.\d+Z$/, 'Z')

/** The metadata of an identity provider. `key` : `idp`, or `stranger`. */
export const metadata = (entity, { key = 'idp', more = '', location = 'https://idp.stories.test/sso?tenant=1', binding = 'HTTP-Redirect' } = {}) =>
  `<?xml version="1.0"?>\n<md:EntityDescriptor xmlns:md="urn:oasis:names:tc:SAML:2.0:metadata" entityID="${escaped(entity)}"${more}><md:IDPSSODescriptor protocolSupportEnumeration="urn:oasis:names:tc:SAML:2.0:protocol"><md:KeyDescriptor use="signing"><ds:KeyInfo ${DSIG}><ds:X509Data><ds:X509Certificate>${KEYS[key].certificate}</ds:X509Certificate></ds:X509Data></ds:KeyInfo></md:KeyDescriptor><md:SingleSignOnService Binding="${BINDINGS}:${binding}" Location="${escaped(location)}"/></md:IDPSSODescriptor></md:EntityDescriptor>`

/** An element with its signature after its issuer. */
function signed(element, id, key) {
  const digest = createHash('sha256').update(element).digest('base64')
  const info = `<ds:CanonicalizationMethod Algorithm="${EXCLUSIVE}"></ds:CanonicalizationMethod><ds:SignatureMethod Algorithm="http://www.w3.org/2001/04/xmldsig-more#rsa-sha256"></ds:SignatureMethod><ds:Reference URI="#${id}"><ds:Transforms><ds:Transform Algorithm="http://www.w3.org/2000/09/xmldsig#enveloped-signature"></ds:Transform><ds:Transform Algorithm="${EXCLUSIVE}"></ds:Transform></ds:Transforms><ds:DigestMethod Algorithm="http://www.w3.org/2001/04/xmlenc#sha256"></ds:DigestMethod><ds:DigestValue>${digest}</ds:DigestValue></ds:Reference>`
  const value = sign('sha256', Buffer.from(`<ds:SignedInfo ${DSIG}>${info}</ds:SignedInfo>`), createPrivateKey({ key: Buffer.from(KEYS[key].key, 'base64'), format: 'der', type: 'pkcs8' })).toString('base64')
  const after = element.indexOf('</saml:Issuer>') + 14
  return `${element.slice(0, after)}<ds:Signature ${DSIG}><ds:SignedInfo>${info}</ds:SignedInfo><ds:SignatureValue>${value}</ds:SignatureValue><ds:KeyInfo><ds:X509Data><ds:X509Certificate>${KEYS[key].certificate}</ds:X509Certificate></ds:X509Data></ds:KeyInfo></ds:Signature>${element.slice(after)}`
}

/** An assertion only the service can read (AES of 256 bits in CBC or GCM, its key by RSA-OAEP). */
function encrypted(assertion, way) {
  const key = randomBytes(32), gcm = way === 'gcm', iv = randomBytes(gcm ? 12 : 16)
  const cipher = createCipheriv(gcm ? 'aes-256-gcm' : 'aes-256-cbc', key, iv)
  const body = Buffer.concat([iv, cipher.update(assertion), cipher.final(), ...(gcm ? [cipher.getAuthTag()] : [])]).toString('base64')
  const service = createPublicKey(createPrivateKey({ key: Buffer.from(KEYS.service, 'base64'), format: 'der', type: 'pkcs1' }))
  const wrapped = publicEncrypt({ key: service, padding: constants.RSA_PKCS1_OAEP_PADDING, oaepHash: 'sha1' }, key).toString('base64')
  const xenc = 'http://www.w3.org/2001/04/xmlenc#'
  return `<saml:EncryptedAssertion ${ASSERTION}><xenc:EncryptedData xmlns:xenc="${xenc}" Type="${xenc}Element"><xenc:EncryptionMethod Algorithm="${gcm ? 'http://www.w3.org/2009/xmlenc11#aes256-gcm' : `${xenc}aes256-cbc`}"/><ds:KeyInfo ${DSIG}><xenc:EncryptedKey><xenc:EncryptionMethod Algorithm="${xenc}rsa-oaep-mgf1p"><ds:DigestMethod Algorithm="http://www.w3.org/2000/09/xmldsig#sha1"/></xenc:EncryptionMethod><xenc:CipherData><xenc:CipherValue>${wrapped}</xenc:CipherValue></xenc:CipherData></xenc:EncryptedKey></ds:KeyInfo><xenc:CipherData><xenc:CipherValue>${body}</xenc:CipherValue></xenc:CipherData></xenc:EncryptedData></saml:EncryptedAssertion>`
}

/**
 * A response, in Base64. `to` : where it is posted, `audience` : who it is for, `request` : the id of the request it answers, `name` : the
 * name id and its format, `attributes` : by name, `sign` : `assertion`, `response`, `both`, `none`, `key` : who signs.
 */
export function response({ entity, to, audience, destination = to, recipient = to, request, name = ['ada', 'persistent'], attributes = {}, sign: what = 'assertion', key = 'idp', issued = 0, from = -60, until = 300, session, status = 'Success', issuer = entity, assertion_issuer = entity, encrypt, change = (text) => text }) {
  const [id, inner] = [randomBytes(10), randomBytes(10)].map((bytes) => `_${bytes.toString('hex')}`), answers = request ? ` InResponseTo="${request}"` : ''
  const values = Object.entries(attributes).map(([attribute, said]) => {
    const { friendly, all } = Array.isArray(said) ? { all: said } : typeof said === 'object' ? said : { all: [said] }
    return `<saml:Attribute${friendly ? ` FriendlyName="${escaped(friendly)}"` : ''} Name="${escaped(attribute)}">${all.map((value) => `<saml:AttributeValue>${escaped(value)}</saml:AttributeValue>`).join('')}</saml:Attribute>`
  }).join('')
  const subject = name ? `<saml:NameID${name[1] ? ` Format="${FORMATS[name[1]]}"` : ''}>${escaped(name[0])}</saml:NameID>` : ''
  let assertion = `<saml:Assertion ${ASSERTION} ID="${inner}" IssueInstant="${instant(issued)}" Version="2.0"><saml:Issuer>${escaped(assertion_issuer)}</saml:Issuer><saml:Subject>${subject}<saml:SubjectConfirmation Method="urn:oasis:names:tc:SAML:2.0:cm:bearer"><saml:SubjectConfirmationData${answers} NotOnOrAfter="${instant(until)}"${recipient ? ` Recipient="${escaped(recipient)}"` : ''}></saml:SubjectConfirmationData></saml:SubjectConfirmation></saml:Subject><saml:Conditions NotBefore="${instant(from)}" NotOnOrAfter="${instant(until)}">${audience ? `<saml:AudienceRestriction><saml:Audience>${escaped(audience)}</saml:Audience></saml:AudienceRestriction>` : ''}</saml:Conditions><saml:AuthnStatement AuthnInstant="${instant(issued)}" SessionIndex="s1"${session ? ` SessionNotOnOrAfter="${instant(session)}"` : ''}><saml:AuthnContext><saml:AuthnContextClassRef>urn:oasis:names:tc:SAML:2.0:ac:classes:Password</saml:AuthnContextClassRef></saml:AuthnContext></saml:AuthnStatement>${values ? `<saml:AttributeStatement>${values}</saml:AttributeStatement>` : ''}</saml:Assertion>`
  if (what === 'assertion' || what === 'both') assertion = signed(assertion, inner, key)
  if (encrypt) assertion = encrypted(assertion, encrypt)
  let whole = `<samlp:Response ${PROTOCOL}${destination ? ` Destination="${escaped(destination)}"` : ''} ID="${id}"${answers} IssueInstant="${instant(issued)}" Version="2.0"><saml:Issuer ${ASSERTION}>${escaped(issuer)}</saml:Issuer><samlp:Status><samlp:StatusCode Value="urn:oasis:names:tc:SAML:2.0:status:${status}"></samlp:StatusCode></samlp:Status>${status === 'Success' ? assertion : ''}</samlp:Response>`
  if (what === 'response' || what === 'both') whole = signed(whole, id, key)
  return Buffer.from(change(whole)).toString('base64')
}

/** The request a browser takes to an identity provider, out of the address it was sent to. */
export function requestOf(address) {
  const query = new URL(address).searchParams
  return { xml: inflateRawSync(Buffer.from(query.get('SAMLRequest'), 'base64')).toString(), relay: query.get('RelayState'), way: query.get('SigAlg'), names: [...query.keys()] }
}
