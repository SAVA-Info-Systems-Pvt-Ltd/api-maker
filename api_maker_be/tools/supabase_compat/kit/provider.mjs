// A provider of sign-ins of the stories' own : it plays GitHub, Keycloak, X and every other one Auth knows, on the port 21600 of this
// machine (place.mjs). The settings of the project send Auth there (`url = "env(AM_COMPAT_PROVIDER)"`). A story says what it answers, flow by
// flow ; what it was asked is kept, so that this is compared too. The name it was asked by tells the side : Supabase's containers
// call this machine host.docker.internal.
import { createHmac, createPrivateKey, createPublicKey, sign } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { port } from '../place.mjs'

const PORT = port(600)
/** What each side calls this server. */
export const addressOf = (side) => `http://${side.name === 'supabase' ? 'host.docker.internal' : '127.0.0.1'}:${PORT}`

/** The keys the realms of this server sign with : of the stories alone, the same at each run, for whoever asks keeps them a while. */
const KEYS = Object.fromEntries(Object.entries(JSON.parse(readFileSync(new URL('keys.json', import.meta.url), 'utf8'))).map(([name, key]) => [name, createPrivateKey({ key, format: 'jwk' })]))
const jwk = (id) => ({ ...createPublicKey(KEYS[id]).export({ format: 'jwk' }), kid: id === 'stranger' ? 'rsa' : id, use: 'sig', alg: id === 'ec' ? 'ES256' : 'RS256' })
const part = (value) => Buffer.from(typeof value === 'string' ? value : JSON.stringify(value)).toString('base64url')

/** An ID token signed with one of the keys (`stranger` : a key nobody published, under the id of one which was). */
export function idToken(claims, key = 'rsa', header = {}) {
  const now = Math.floor(Date.now() / 1000)
  const { alg, kid } = jwk(key), said = Object.fromEntries(Object.entries({ iat: now, exp: now + 300, ...claims }).filter(([, value]) => value !== undefined))
  const text = `${part({ alg, kid, typ: 'JWT', ...header })}.${part(said)}`
  return `${text}.${sign('sha256', Buffer.from(text), { key: KEYS[key], dsaEncoding: 'ieee-p1363' }).toString('base64url')}`
}

const sorted = (pairs) => Object.fromEntries([...pairs].sort(([a], [b]) => (a < b ? -1 : 1)))
const escaped = (text) => encodeURIComponent(text).replace(/[!'()*]/g, (letter) => `%${letter.charCodeAt(0).toString(16).toUpperCase()}`)

/** The parameters of a header of OAuth 1.0a, with whether its signature is the one of the client `twitter-secret`. */
function signedBy(header, method, address, query, secret) {
  const said = Object.fromEntries(header.slice(6).split(',').map((one) => one.trim().match(/^([^=]+)="(.*)"$/).slice(1)).map(([name, value]) => [name, decodeURIComponent(value)]))
  const { oauth_signature: signature, ...signed } = said
  const text = [...Object.entries(signed), ...query].map(([name, value]) => [escaped(name), escaped(value)]).sort(([a, b], [c, d]) => (a === c ? (b < d ? -1 : 1) : a < c ? -1 : 1)).map((pair) => pair.join('=')).join('&')
  const right = createHmac('sha1', `twitter-secret&${escaped(secret)}`).update(`${method}&${escaped(address)}&${escaped(text)}`).digest('base64')
  return { ...said, oauth_nonce: '<nonce>', oauth_timestamp: '<time>', oauth_signature: signature === right ? '<right>' : '<wrong>' }
}

const flows = new Map()
let server, tellers = 0

function answer(request, response, body) {
  const host = request.headers.host ?? '', side = host.startsWith('host.docker.internal') ? 'supabase' : 'engine'
  const { pathname, searchParams } = new URL(request.url, `http://${host}`)
  const give = (status, said, type = 'application/json') => { response.writeHead(status, { 'content-type': type }); response.end(typeof said === 'string' ? said : JSON.stringify(said)) }
  const realm = pathname.match(/^(\/realms\/[^/]+)\/(\.well-known\/openid-configuration|certs)$/)
  if (realm) {
    const issuer = `http://${host}${realm[1]}`
    if (realm[2] === 'certs') return give(200, { keys: [jwk('rsa'), jwk('ec')] })
    return give(200, { issuer, authorization_endpoint: `${issuer}/auth`, token_endpoint: `${issuer}/token`, userinfo_endpoint: `${issuer}/me`, jwks_uri: `${issuer}/certs`, ...(realm[1].endsWith('/both') ? { id_token_signing_alg_values_supported: ['RS256', 'ES256'] } : {}) })
  }
  const authorization = request.headers.authorization ?? '', form = new URLSearchParams(body)
  const own = authorization.startsWith('OAuth ') ? Object.fromEntries([...authorization.matchAll(/(oauth_token)="([^"]*)"/g)].map(([, name, value]) => [name, decodeURIComponent(value)])) : {}
  // The flow : of the code, of the access token, or (OAuth 1.0a, whose first request has neither) the last one of the side.
  const code = form.get('code') ?? own.oauth_token?.replace(/^token-of-/, '') ?? authorization.match(/token-of-(\S+)/)?.[1]
  const flow = flows.get(`${side}/${code ?? flows.get(side)}`)
  if (!flow) return give(404, { error: 'no such flow' })
  const secret = pathname === '/1.1/account/verify_credentials.json' ? 'secret-of-the-user' : ''
  const who = authorization.startsWith('Basic ') ? `Basic ${Buffer.from(authorization.slice(6), 'base64')}` : authorization.startsWith('OAuth ') ? signedBy(authorization, request.method, `http://${host}${pathname}`, [...searchParams], secret) : authorization
  const more = Object.fromEntries(['content-type', 'notion-version', 'client-id'].map((name) => [name, request.headers[name]]).filter(([, value]) => value))
  flow.asked.push({ method: request.method, path: pathname, ...(searchParams.size ? { query: sorted(searchParams) } : {}), ...(who ? { authorization: who } : {}), ...more, ...(body ? { form: sorted(form) } : {}) })
  if (pathname === '/oauth/request_token') return give(flow.refuses ? 401 : 200, `oauth_token=${flow.code}&oauth_token_secret=secret-of-the-request&oauth_callback_confirmed=true`, 'application/x-www-form-urlencoded')
  if (pathname === '/oauth/access_token' && request.method === 'GET') return give(200, `oauth_token=token-of-${flow.code}&oauth_token_secret=secret-of-the-user&user_id=7&screen_name=x`, 'application/x-www-form-urlencoded')
  if (request.method === 'POST') {
    if (flow.basic === false && authorization) return give(401, { error: 'invalid_client' })
    if (flow.refuses) return give(400, { error: 'invalid_grant', error_description: 'The code is none.' })
    const tokens = { access_token: `token-of-${flow.code}`, token_type: 'bearer', expires_in: 3600, ...flow.token }
    return flow.as_form ? give(200, new URLSearchParams(tokens).toString(), 'application/x-www-form-urlencoded; charset=utf-8') : give(200, tokens)
  }
  const page = flow.pages?.[pathname]
  return page === undefined ? give(404, { error: 'no such page' }) : give(200, page)
}

/** This server, as a story of one side uses it. */
export class Provider {
  static async of(side) {
    if (!tellers++) {
      server = createServer((request, response) => {
        let body = ''
        request.setEncoding('utf8').on('data', (part) => (body += part)).on('end', () => { try { answer(request, response, body) } catch (error) { response.writeHead(500); response.end(String(error.stack)) } })
      })
      await new Promise((ready, broken) => server.once('error', broken).listen(PORT, ready))
    }
    return Object.assign(new Provider(), { side, address: addressOf(side), count: 0 })
  }

  /**
   * What it answers of the next flow : `token` (more of the answer with the tokens), `pages` (of its API, by path), `basic: false` (it
   * takes no client in the header), `as_form` (the tokens as a form), `refuses` (no tokens at all). Gives the code of the flow.
   */
  flow(said = {}) {
    const code = `code${++this.count}`
    flows.set(`${this.side.name}/${code}`, { code, asked: [], ...said }).set(this.side.name, code)
    return code
  }

  /** What it was asked in a flow. */
  asked(code) { return flows.get(`${this.side.name}/${code}`).asked }

  /** An issuer of this server. */
  realm(name) { return `${this.address}/realms/${name}` }

  async close() { if (!--tellers) await new Promise((ended) => { server.close(ended); server.closeAllConnections() }) }
}
