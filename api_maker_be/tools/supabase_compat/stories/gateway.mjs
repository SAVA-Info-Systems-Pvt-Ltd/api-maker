// What stands before the services : which address is whose, preflights, keys, and requests which are none.
import { request } from 'node:http'
import { signed } from '../side.mjs'

const KEEP = ['content-type', 'www-authenticate', 'location', 'access-control-allow-origin', 'access-control-allow-methods', 'access-control-allow-headers', 'access-control-max-age']

export default async function gateway(side) {
  const { hostname, port } = new URL(side.base)
  /** A request as it is written, its path too (`fetch` would mend it). (An address of no service : API Maker lets a page read that
   * answer too.) */
  const ask = (step, method, path, { headers = {}, body, shape = (text) => text } = {}) => new Promise((done) => {
    const asked = request({ hostname, port, method, path, headers: { 'accept-profile': 'probe', ...headers }, agent: false }, (got) => {
      let text = ''; got.setEncoding('utf8'); got.on('data', (part) => (text += part)); got.on('end', () => {
        if (step) side.note(step, { status: got.statusCode, body: shape(text), ...Object.fromEntries(KEEP.filter((name) => got.headers[name] !== undefined && !(name === 'access-control-allow-origin' && text.includes('no Route matched'))).map((name) => [name, got.headers[name]])) })
        done({ status: got.statusCode, text, headers: got.headers })
      })
    })
    asked.on('error', (error) => { if (step) side.note(step, `it broke off : ${error.code}`); done({}) }); asked.end(body)
  })
  const key = { apikey: side.anon }, secret = { apikey: side.service }
  // What is long, or new at each version, by its beginning.
  const begins = (text) => (text.length > 300 ? `${text.slice(0, 60)}…` : text)

  // ───────────── addresses, with a slash less and a slash more
  for (const path of ['/rest/v1', '/rest/v1/', '/auth/v1', '/auth/v1/', '/storage/v1', '/storage/v1/', '/graphql/v1', '/graphql/v1/', '/realtime/v1', '/realtime/v1/', '/realtime/v1/api', '/functions/v1', '/functions/v1/', '/rest', '/rest/v2/shelves', '/REST/V1/shelves', '/rest/v1shelves', '/auth/v1/health', '/.well-known/oauth-authorization-server', '/auth/v1/.well-known/oauth-authorization-server', '/auth/v1/.well-known/openid-configuration', '/auth/v1/.well-known/jwks.json', '/storage/v1/.well-known/jwks.json']) {
    await ask(`GET ${path}`, 'GET', path, { shape: begins }); await ask(`GET ${path}, with a key`, 'GET', path, { headers: key, shape: begins })
  }
  for (const [step, path] of [['two slashes at the beginning', '//rest/v1/shelves?select=id&limit=1'], ['two slashes within', '/rest/v1//shelves?select=id&limit=1'], ['two slashes of Auth', '/auth/v1//health'], ['a dot', '/rest/v1/./shelves?select=id&limit=1'], ['a way up', '/rest/v1/shelves/../shelves?select=id&limit=1'], ['a slash which is escaped', '/rest%2Fv1/shelves?select=id&limit=1'], ['a letter which is escaped', '/rest/v1/%73helves?select=id&limit=1'], ['a slash after a table', '/rest/v1/shelves/?select=id&limit=1'], ['an empty query', '/rest/v1/shelves?'], ['two questions', '/rest/v1/shelves?select=id?limit=1'], ['a hash', '/rest/v1/shelves?select=id&limit=1#x'], ['a broken escape', '/rest/v1/shelves?label=eq.%zz&select=id'], ['a space', '/rest/v1/shelves?label=eq.a%20b&select=id']]) await ask(step, 'GET', path, { headers: secret, shape: begins })
  await ask('a long address', 'GET', `/rest/v1/shelves?select=id&id=in.(${Array.from({ length: 1200 }, (_, at) => at + 900000).join(',')})`, { headers: secret })

  // ───────────── the key and the token
  const user = signed({ sub: '7a1f3c52-5bd0-4c9b-9a3e-0b6f0c0a4d11' }), places = { rest: '/rest/v1/shelves?select=id&limit=1', auth: '/auth/v1/user', storage: `/storage/v1/bucket?search=${side.run}`, graphql: '/graphql/v1' }
  for (const [place, path] of Object.entries(places)) for (const [step, headers] of [['nobody', {}], ['a key of nobody', { apikey: 'sb_publishable_x' }], ['an older key', { apikey: side.said.ANON_KEY }], ['the key as a token', { authorization: `Bearer ${side.anon}` }], ['the key in both', { apikey: side.anon, authorization: `Bearer ${side.anon}` }], ['the secret key as a token', { authorization: `Bearer ${side.service}` }], ['a user alone', { authorization: `Bearer ${user}` }], ['a user with the key', { apikey: side.anon, authorization: `Bearer ${user}` }], ['a user with the secret key', { apikey: side.service, authorization: `Bearer ${user}` }], ['a token which is none', { apikey: side.anon, authorization: 'Bearer x' }], ['another scheme', { apikey: side.anon, authorization: 'Basic YTpi' }], ['an empty token', { apikey: side.anon, authorization: '' }]]) await ask(`${place} : ${step}`, place === 'graphql' ? 'POST' : 'GET', path, { headers: { ...headers, ...(place === 'graphql' ? { 'content-type': 'application/json' } : {}) }, body: place === 'graphql' ? '{"query":"{ __typename }"}' : undefined, shape: begins })

  // ───────────── how the header of a token is written (an app says `Bearer` twice, or a token which is `undefined`)
  const written = {
    'small letters': `bearer ${user}`, 'capital letters': `BEARER ${user}`, 'mixed letters': `bEaReR ${user}`, 'two spaces': `Bearer  ${user}`, 'a tab': `Bearer\t${user}`, 'the word twice': `Bearer Bearer ${user}`,
    'a word behind': `Bearer ${user} x`, 'a comma': `Bearer, ${user}`, 'no word': user, 'another word': `Token ${user}`, 'a password': 'Basic YTpi', 'the word alone': 'Bearer', 'two of them': `Bearer ${user}, Bearer ${user}`,
    'in quotes': `Bearer "${user}"`, 'undefined': 'Bearer undefined', 'null': 'Bearer null', 'nothing': '', 'the key without its word': side.anon, 'the key behind small letters': `bearer ${side.anon}`
  }
  const asks = { ...places, functions: '/functions/v1/guarded', realtime: '/realtime/v1/api/broadcast' }, said = JSON.stringify({ messages: [{ topic: `written-${side.run}`, event: 'e', payload: {} }] })
  for (const [place, path] of Object.entries(asks)) for (const [step, authorization] of Object.entries(written)) await ask(`${place}, a token : ${step}`, place === 'realtime' ? 'POST' : 'GET', path, { headers: { ...key, authorization, ...(place === 'realtime' ? { 'content-type': 'application/json' } : {}) }, body: place === 'realtime' ? said : undefined })

  // ───────────── what needs no token, asked with one which is good for nothing (an app keeps the header of a session which ended)
  const kept = { 'which is undefined': 'Bearer undefined', 'which ended': `Bearer ${signed({ sub: '7a1f3c52-5bd0-4c9b-9a3e-0b6f0c0a4d11', exp: 1700000000 })}`, 'of somebody who is gone': `Bearer ${user}` }
  const nobody = { email: `nobody-${side.run}@example.com`, password: 'wrong-1' }
  for (const [what, method, path, body] of [
    ['sign in', 'POST', '/token?grant_type=password', nobody], ['refresh', 'POST', '/token?grant_type=refresh_token', { refresh_token: 'none' }], ['a code', 'POST', '/token?grant_type=pkce', { auth_code: 'none', code_verifier: 'x'.repeat(43) }], ['sign up', 'POST', '/signup', {}],
    ['a mail to sign in', 'POST', '/otp', { email: nobody.email, create_user: false }], ['forgot', 'POST', '/recover', { email: nobody.email }], ['the code of a mail', 'POST', '/verify', { type: 'signup', email: nobody.email, token: '123456' }], ['once more', 'POST', '/resend', { type: 'signup', email: nobody.email }],
    ['the settings', 'GET', '/settings'], ['the health', 'GET', '/health'], ['the keys', 'GET', '/.well-known/jwks.json'], ['to a provider', 'GET', '/authorize?provider=nothing'], ['single sign-on', 'POST', '/sso', { domain: 'nothing.example' }], ['sign out', 'POST', '/logout'], ['its user', 'GET', '/user'], ['its factors', 'POST', '/factors', { factor_type: 'totp' }], ['all users', 'GET', '/admin/users']
  ]) for (const [which, authorization] of Object.entries(kept)) await ask(`${what}, with a token ${which}`, method, `/auth/v1${path}`, { headers: { ...key, authorization, ...(body ? { 'content-type': 'application/json' } : {}) }, body: body && JSON.stringify(body), shape: begins })
  // The files of a public bucket, and the ones of a link.
  const bucket = `gate-${side.run}`, storage = (method, path, body, type = 'application/json') => ask(null, method, `/storage/v1${path}`, { headers: { ...secret, 'content-type': type }, body })
  await storage('POST', '/bucket', JSON.stringify({ id: bucket, name: bucket, public: true })); await storage('POST', `/object/${bucket}/a.txt`, 'hello', 'text/plain')
  const link = JSON.parse((await storage('POST', `/object/sign/${bucket}/a.txt`, JSON.stringify({ expiresIn: 600 }))).text).signedURL
  for (const [what, method, path] of [['a public file', 'GET', `/object/public/${bucket}/a.txt`], ['a public file without the word', 'GET', `/object/${bucket}/a.txt`], ['what is said of a public file', 'GET', `/object/info/public/${bucket}/a.txt`], ['a link', 'GET', link], ['a public picture', 'GET', `/render/image/public/${bucket}/a.txt?width=10`], ['what TUS can', 'OPTIONS', '/upload/resumable'], ['a list', 'POST', `/object/list/${bucket}`]])
    for (const [which, authorization] of Object.entries(kept)) await ask(`${what}, with a token ${which}`, method, `/storage/v1${path}`, { headers: { ...key, authorization, ...(method === 'POST' ? { 'content-type': 'application/json' } : {}) }, body: method === 'POST' ? JSON.stringify({ prefix: '' }) : undefined, shape: begins })

  // ───────────── preflights, and what is none
  const origin = { origin: 'http://localhost:3000' }, before = { ...origin, 'access-control-request-method': 'PATCH', 'access-control-request-headers': 'authorization,x-own' }
  for (const path of ['/rest/v1/shelves', '/auth/v1/token', '/storage/v1/object/b/a.txt', '/graphql/v1', '/realtime/v1/api/broadcast', '/functions/v1/nobody']) { await ask(`a preflight of ${path}`, 'OPTIONS', path, { headers: before }); await ask(`OPTIONS of ${path}`, 'OPTIONS', path, { headers: { ...origin, ...key } }) }
  await ask('a preflight which asks for no header', 'OPTIONS', '/rest/v1/shelves', { headers: { ...origin, 'access-control-request-method': 'GET' } }); await ask('an answer to another origin', 'GET', places.rest, { headers: { ...key, ...origin } }); await ask('an error to another origin', 'GET', '/rest/v1/nothing', { headers: { ...key, ...origin } })

  // ───────────── the documents of the services
  await ask('what Auth says of itself', 'GET', '/auth/v1/health', { headers: key }); await ask('its settings', 'GET', '/auth/v1/settings', { headers: key }); await ask('the version of Storage', 'GET', '/storage/v1/version'); await ask('the state of Storage', 'GET', '/storage/v1/status')
}
