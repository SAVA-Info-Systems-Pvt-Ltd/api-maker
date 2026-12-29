// SSO with SAML 2.0, on a side of the comparison : the identity providers the server's key adds, the way to one, and what one posts back,
// good and bad. The identity provider is kit/saml.mjs.
import { createHash } from 'node:crypto'
import { Auth, textOf } from '../kit/people.mjs'
import { metadata, requestOf, response } from '../kit/saml.mjs'
import { sorted } from '../side.mjs'

const NOBODY = '11111111-1111-4111-8111-111111111111', PAGE = 'http://localhost:3000/welcome', VERIFIER = 'a-verifier-of-the-story-which-is-long-enough-0123456789'
const s256 = (text) => createHash('sha256').update(text).digest('base64url')

export default async function tell(side) {
  const auth = new Auth(side), ask = (...given) => auth.ask(...given), at = '/admin/sso/providers', run = side.run
  const sp = `${side.said.API_URL}/auth/v1/sso`, entity = (name) => `https://idp.stories.test/${name}-${run}`, domain = (name) => `${name}-${run}.test`
  const server = (step, method, path, body) => ask(step, method, path, body, 'service')
  const clean = (xml) => xml.replace(/<(\w+:)?X509Certificate>[^<]+/g, '<$1X509Certificate>…').replace(/validUntil="[^"]+"/g, 'validUntil="<time>"')
  await side.sql(`delete from auth.sso_providers`)

  const meta = async (step, path) => {
    const got = await side.ask(null, 'GET', `/auth/v1${path}`)
    side.note(step, { status: got.status, body: clean(got.text), ...Object.fromEntries(['content-type', 'cache-control', 'content-disposition'].map((name) => [name, got.headers.get(name)])) })
  }
  await meta('the metadata of the service', '/sso/saml/metadata')
  await meta('the metadata as a file', '/sso/saml/metadata?download=true')
  await meta('the metadata of nobody', `/sso/${NOBODY}/saml/metadata`); await meta('the metadata of no id', '/sso/x/saml/metadata')

  // The identity providers of the project.
  await server('none', 'GET', at); await ask('a user asks', 'GET', at)
  const add = (step, body) => server(`add ${step}`, 'POST', at, body)
  const xml = metadata(entity('one'))
  await add('nothing', {}); await add('no JSON', '{'); await add('another type', { type: 'oidc', metadata_xml: xml }); await add('no metadata', { type: 'saml' }); await add('both kinds of metadata', { type: 'saml', metadata_xml: xml, metadata_url: 'https://a.test' })
  for (const url of ['http://idp.test/x', 'not an address', '/path', 'ftp://x']) await add(`the address ${url}`, { type: 'saml', metadata_url: url })
  await add('another format of names', { type: 'saml', metadata_xml: xml, name_id_format: 'x' }); await add('text which is no metadata', { type: 'saml', metadata_xml: 'x' }); await add('XML which is no metadata', { type: 'saml', metadata_xml: '<a/>' })
  await add('metadata without a name', { type: 'saml', metadata_xml: metadata('') })
  await add('metadata of a service', { type: 'saml', metadata_xml: `<md:EntityDescriptor xmlns:md="urn:oasis:names:tc:SAML:2.0:metadata" entityID="x"></md:EntityDescriptor>` })
  await add('metadata of two', { type: 'saml', metadata_xml: metadata('x').replace(/<md:IDPSSODescriptor.*<\/md:IDPSSODescriptor>/, (one) => one + one) })
  await add('domains of another kind', { type: 'saml', metadata_xml: xml, domains: [1] }); await add('a mapping of another kind', { type: 'saml', metadata_xml: xml, attribute_mapping: 'x' })
  const one = await add('one', { type: 'saml', metadata_xml: xml, domains: [domain('one'), domain('Also')], attribute_mapping: { keys: { name: { name: 'cn' }, given_name: { names: ['gn', 'givenName'] }, groups: { name: 'groups', array: true }, plan: { name: 'plan', default: 'free' }, level: { default: 3 }, x: { name: 'x', other: 1 } } }, resource_id: `res-${run}`, unknown: 1 })
  await add('one again', { type: 'saml', metadata_xml: xml }); await add('another one with its domain', { type: 'saml', metadata_xml: metadata(entity('two')), domains: [domain('one')] })
  const two = await add('two, with a scope of its own', { type: 'saml', metadata_xml: metadata(entity('two')), domains: [domain('two')], dedicated_scope: true, name_id_format: 'urn:oasis:names:tc:SAML:1.1:nameid-format:emailAddress' })
  const off = await add('three, which is off', { type: 'saml', metadata_xml: metadata(entity('three')), domains: [domain('three')], disabled: true })
  const listed = await side.ask(null, 'GET', `/auth/v1${at}`, { as: 'service' })
  side.note('all of them', sorted((listed.json?.items ?? []).sort((a, b) => (a.saml.entity_id < b.saml.entity_id ? -1 : 1))))
  await server('by their resource', 'GET', `${at}?resource_id=res-${run}`); await server('by the start of their resource', 'GET', `${at}?resource_id_prefix=re`); await server('by a resource of nobody', 'GET', `${at}?resource_id=x`)
  await server('one', 'GET', `${at}/${one.id}`); await server('one by its resource', 'GET', `${at}/resource_res-${run}`); await server('nobody', 'GET', `${at}/${NOBODY}`); await server('no id', 'GET', `${at}/x`); await server('a resource of nobody', 'GET', `${at}/resource_x`)
  const change = (step, body, id = one.id) => server(`change ${step}`, 'PUT', `${at}/${id}`, body)
  await change('nothing', {}); await change('its domains', { domains: [domain('one'), domain('new')] }); await change('to a domain of another one', { domains: [domain('two')] }); await change('to no domain', { domains: [] }); await change('its domains back', { domains: [domain('one')] })
  await change('its resource', { resource_id: `rose-${run}` }); await change('to no resource', { resource_id: '' }); await change('its mapping', { attribute_mapping: { keys: { name: { name: 'cn' }, given_name: { names: ['gn', 'givenName'] }, groups: { name: 'groups', array: true }, plan: { name: 'plan', default: 'free' }, level: { default: 3 } } } })
  await change('its scope', { dedicated_scope: true }); await change('its metadata', { metadata_xml: xml.replace('?tenant=1', '?tenant=2') }); await change('the metadata of another one', { metadata_xml: metadata(entity('two')) }); await change('its format', { name_id_format: 'urn:oasis:names:tc:SAML:2.0:nameid-format:transient' }); await change('its format back', {}); await change('off', { disabled: true }); await change('on', { disabled: false }); await change('nobody', {}, NOBODY)
  await meta('the metadata of its own scope', `/sso/${two.id}/saml/metadata`); await meta('the metadata of one without a scope', `/sso/${one.id}/saml/metadata`)

  // The way to one.
  const go = async (step, body, as) => {
    const answer = await ask(null, 'POST', '/sso', { skip_http_redirect: true, ...body }, as)
    if (!answer.url) { side.note(`go ${step}`, answer); return {} }
    const { xml: request, relay, way, names } = requestOf(answer.url), id = request.match(/ ID="([^"]+)"/)[1]
    const row = await side.sql(`select redirect_to, request_id = '${id}', flow_state_id is not null from auth.saml_relay_states where id = '${relay}'`)
    side.note(`go ${step}`, { to: answer.url.split(/SAMLRequest/)[0], names, way, row, request: request.replace(id, id.replace(/[0-9a-f]+$/, '<id>')) })
    return { id, relay, url: answer.url }
  }
  await go('nowhere', {}); await go('to two at once', { provider_id: one.id, domain: 'x' }); await go('to nobody', { provider_id: NOBODY }); await go('to a domain of nobody', { domain: 'nobody.test' }); await go('to no id', { provider_id: 'x' })
  await go('to one', { provider_id: one.id, redirect_to: PAGE }); await go('by a domain', { domain: domain('one') }); await go('by a domain in capital letters', { domain: domain('one').toUpperCase() }); await go('to one with a scope', { provider_id: two.id }); await go('to one which is off', { provider_id: off.id })
  await go('to a page which is not allowed', { provider_id: one.id, redirect_to: 'http://evil.test' }); await go('with half of PKCE', { provider_id: one.id, code_challenge: s256(VERIFIER) }); await go('with another way of PKCE', { provider_id: one.id, code_challenge: s256(VERIFIER), code_challenge_method: 's512' })
  await ask(null, 'POST', '/sso', { provider_id: one.id })
  side.note('the browser goes', { to: auth.location?.split('?')[0] })

  // What one posts back.
  const kept = async (step, id) => { const row = await side.sql(`select jsonb_build_object('email', u.email, 'confirmed', u.email_confirmed_at is not null, 'sso', u.is_sso_user, 'app', u.raw_app_meta_data, 'user', u.raw_user_meta_data, 'identities', (select jsonb_agg(jsonb_build_object('provider', provider, 'id', provider_id, 'data', identity_data)) from auth.identities i where i.user_id = u.id), 'ends', (select max(round(extract(epoch from not_after - created_at) / 100)) from auth.sessions s where s.user_id = u.id)) from auth.users u where u.id = '${id}'`); side.note(step, row ? sorted(JSON.parse(row)) : 'nobody') }
  const form = { 'content-type': 'application/x-www-form-urlencoded' }
  const post = async (step, said, { relay, to = `${sp}/saml/acs`, more = '' } = {}) => {
    const body = new URLSearchParams({ ...(said === undefined ? {} : { SAMLResponse: said }), ...(relay === undefined ? {} : { RelayState: relay }) })
    const said_of = ask(null, 'POST', to.replace(`${side.said.API_URL}/auth/v1`, ''), `${body}${more}`, null, form)
    await said_of
    // (The original answers the whole response again, in the address of the page. Here it is told what is wrong with it.)
    side.note(step, { to: textOf((auth.location ?? '').replace(/(SAML\+Assertion\+is\+not\+valid)[^&]*/, '$1…')) })
    const token = new URLSearchParams(auth.location?.split('#')[1] ?? '').get('access_token')
    if (token) await kept(`${step} : who is kept`, JSON.parse(Buffer.from(token.split('.')[1], 'base64url')).sub)
    return auth.location
  }
  const mine = { entity: entity('one'), to: `${sp}/saml/acs`, audience: `${sp}/saml/metadata` }
  const mail = auth.mail('ada'), attributes = { cn: 'Ada Lovelace', GivenName: 'Ada', groups: ['a', 'b'], mail }
  const asked = async () => { const answer = await ask(null, 'POST', '/sso', { provider_id: one.id, skip_http_redirect: true, redirect_to: PAGE }); const { xml: request, relay } = requestOf(answer.url); return { request: request.match(/ ID="([^"]+)"/)[1], relay } }
  /** A whole sign-in : asked, and answered with some parts of the answer changed. */
  const sign = async (step, more = {}, over = {}) => { const { request, relay } = await asked(); return post(step, response({ ...mine, request, attributes, ...more }), { relay, ...over }) }
  await sign('ada'); await sign('ada again', { attributes: { ...attributes, cn: 'Ada L.' } })
  await sign('the response is signed', { sign: 'response' }); await sign('both are signed', { sign: 'both' })
  await sign('nothing is signed', { sign: 'none' }); await sign('a stranger signed', { key: 'stranger' }); await sign('changed after it was signed', { change: (text) => text.replace('Ada Lovelace', 'Eve') })
  await sign('an address as the name', { name: [auth.mail('Bea').replace('bea', 'Bea'), 'email'], attributes: {} }); await sign('a name of no format', { name: ['cleo', ''], attributes: { email: auth.mail('cleo') } }); await sign('an unspecified name', { name: ['dia', 'unspecified'], attributes: { mail: auth.mail('dia') } })
  await sign('a name for a while', { name: ['tmp', 'transient'] }); await sign('a name for a while, and an id', { name: ['tmp', 'transient'], attributes: { 'urn:oasis:names:tc:SAML:attribute:subject-id': 'fay@idp', mail: auth.mail('fay') } }); await sign('an id by its friendly name', { name: ['tmp', 'transient'], attributes: { uid: { friendly: 'URN:oasis:names:tc:SAML:attribute:subject-id', all: ['gil'] }, mail: auth.mail('gil') } })
  await sign('no name', { name: null }); await sign('no address', { name: ['hal', 'persistent'], attributes: { cn: 'Hal' } }); await sign('an address by its number', { name: ['ida', 'persistent'], attributes: { 'urn:oid:0.9.2342.19200300.100.1.3': auth.mail('ida') } })
  await sign('a session which ends', { name: ['jon', 'persistent'], attributes: { mail: auth.mail('jon') }, session: 1000 })
  await sign('for another service', { audience: 'https://other.test' }); await sign('for nobody', { audience: null }); await sign('to another address', { destination: 'https://other.test' }); await sign('to no address', { destination: null }); await sign('received elsewhere', { recipient: 'https://other.test' }); await sign('received nowhere', { recipient: null })
  await sign('of another issuer', { issuer: entity('two') }); await sign('its assertion of another issuer', { assertion_issuer: entity('two') }); await sign('to another request', { request: 'id-x' }); await sign('too late', { until: -200, from: -400 }); await sign('a little late', { until: -100, from: -400 }); await sign('too early', { from: 200 }); await sign('issued long ago', { issued: -100 }); await sign('it said no', { status: 'Responder' })
  await sign('encrypted', { encrypt: 'cbc' }); await auth.log('the log')
  // (One side alone reads it : the log goes on after it.)
  await sign('encrypted, the other way', { encrypt: 'gcm' }); await auth.log()
  await post('nothing', undefined); await post('no Base64', '%%%'); await post('no XML', Buffer.from('x').toString('base64')); await post('of nobody', response({ ...mine, entity: 'https://nobody.test', attributes })); await post('an artifact', undefined, { more: '&SAMLart=x' })
  await post('a state of nobody', response({ ...mine, attributes }), { relay: NOBODY }); await post('a state which is none', response({ ...mine, attributes }), { relay: 'x' })
  { const { request, relay } = await asked(), said = response({ ...mine, request, attributes }); await post('a state', said, { relay }); await post('a state a second time', said, { relay }) }
  { const { request, relay } = await asked(); await side.sql(`update auth.saml_relay_states set created_at = now() - interval '6 minutes' where id = '${relay}'`); await post('a state which is old', response({ ...mine, request, attributes }), { relay }) }
  // Sent by the identity provider itself, nobody asked.
  await post('unasked', response({ ...mine, attributes })); await post('unasked, to a page', response({ ...mine, attributes }), { relay: PAGE }); await post('unasked, to a page which is not allowed', response({ ...mine, attributes }), { relay: 'http://evil.test/x' }); await post('unasked, to a path', response({ ...mine, attributes }), { relay: '/inside' }); await post('unasked, it names a request', response({ ...mine, attributes, request: 'id-lost' })); await post('unasked, to another address', response({ ...mine, attributes, destination: 'https://other.test' })); await post('unasked, by one which is off', response({ ...mine, entity: entity('three'), attributes }))
  // A scope of its own.
  const own = { entity: entity('two'), to: `${sp}/${two.id}/saml/acs`, audience: `${sp}/${two.id}/saml/metadata`, attributes: { mail: auth.mail('kim') }, name: ['kim', 'persistent'] }
  await post('in its scope', response(own), { to: own.to }); await post('its scope, at the door of all', response(own)); await post('at the door of all, for all', response({ ...own, to: mine.to, audience: mine.audience })); await post('another one, at its door', response({ ...mine, to: own.to, audience: own.audience, attributes }), { to: own.to }); await post('at the door of nobody', response(own), { to: `${sp}/${NOBODY}/saml/acs` }); await post('at no door', response(own), { to: `${sp}/x/saml/acs` })
  // PKCE.
  { const answer = await ask(null, 'POST', '/sso', { provider_id: one.id, skip_http_redirect: true, redirect_to: PAGE, code_challenge: s256(VERIFIER), code_challenge_method: 's256' }), { xml: request, relay } = requestOf(answer.url)
    const page = await post('with PKCE', response({ ...mine, request: request.match(/ ID="([^"]+)"/)[1], attributes }), { relay }), auth_code = new URL(page).searchParams.get('code')
    await ask('exchange', 'POST', '/token?grant_type=pkce', { auth_code, code_verifier: VERIFIER }) }
  // Somebody with a password has the same address : it is another account.
  await auth.signUp('lea'); await sign('the address of somebody else', { name: ['lea', 'persistent'], attributes: { mail: auth.mail('lea') } })
  await server('one goes', 'DELETE', `${at}/${one.id}`); await server('one went', 'DELETE', `${at}/${one.id}`); await sign('one which went').catch(() => side.note('one which went', 'nobody to go to'))
  await side.sql(`delete from auth.sso_providers`)
  await auth.log('the log of the rest')
}
