// Edge Functions (`/functions/v1`) : what the gateway does before one, what one is told and finds, each kind of answer, one which
// fails, one which goes on, a WebSocket.
import { OF_BOTH } from '../place.mjs'
import { token, signed, pause } from '../side.mjs'

/** Headers which are of the connection, new at each request, or of the program in front. (How an answer is packed on its way has steps
 * of its own. `access-control-expose-headers` : API Maker lets a page read every header of an answer.) */
const NOT_COMPARED = /^(date|connection|keep-alive|transfer-encoding|server|via|x-kong-.*|content-length|sb-request-id|x-request-id|x-served-by|content-encoding|vary|access-control-expose-headers)$/, NOT_TOLD = /^connection$/

export default async function functions(side) {
  const run = side.run, F = '/functions/v1'
  const ask = async (step, method, path, { as = null, headers = {}, body, timed = false } = {}) => {
    const begun = Date.now(), got = await side.ask(null, method, `${F}${path}`, { as, headers, body }).catch(() => undefined)
    if (Date.now() - begun > 5000 && process.env.AM_COMPAT_SLOW) console.error(side.name, step, method, path, Date.now() - begun)
    if (!got) return side.note(step, 'it broke off'), {}
    const told = Object.fromEntries([...got.headers].filter(([name]) => !NOT_COMPARED.test(name)))
    if (step) side.note(step, { status: got.status, body: got.text, ...told, ...(timed ? { slow: Date.now() - begun > 5000 } : {}) })
    return got
  }

  // ───────────── each kind of request, each kind of answer
  for (const method of ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS']) await ask(`${method}`, method, '/open', method === 'GET' || method === 'HEAD' || method === 'OPTIONS' ? {} : { body: `by ${method}`, headers: { 'content-type': 'text/plain' } })
  await ask('a preflight', 'OPTIONS', '/open', { headers: { origin: 'http://localhost:3000', 'access-control-request-method': 'POST', 'access-control-request-headers': 'authorization, x-own' } })
  for (const [step, path] of [['a path below', '/open/a/b'], ['a path with signs', '/open/a%20b/%C3%BC?x=1&y=a%2Bb&x=2'], ['a slash more', '/open/'], ['two slashes', '//open'], ['a name in capitals', '/OPEN'], ['none of that name', '/nobody'], ['no name', ''], ['no name, a slash', '/'], ['what they share', '/_shared'], ['a way up', '/open/../guarded'], ['one which is switched off', '/switched-off'], ['one whose file is named', '/moved-entry'], ['one which is an object', '/exported/a?b=1'], ['a server of Node', '/node-server/a?b=1']]) await ask(step, 'GET', path)
  await ask('a server of Node, sent something', 'POST', '/node-server', { body: 'some words', headers: { 'content-type': 'text/plain' } })
  for (const kind of ['text', 'bytes', 'nothing', 'moved', 'teapot', 'throws', 'events', 'none', 'html', 'cookies', 'packed', 'long', 'headers-odd', 'rejects']) await ask(`answers ${kind}`, 'GET', `/open?kind=${kind}`)
  await ask('after it failed', 'GET', '/open?kind=text')
  const form = new FormData(); form.append('name', 'Ann'); form.append('file', new Blob(['abc'], { type: 'text/plain' }), 'a.txt'); await ask('a form', 'POST', '/open?kind=form', { body: form })
  await ask('fields of a page', 'POST', '/open?kind=form', { body: 'a=1&b=%C3%BC', headers: { 'content-type': 'application/x-www-form-urlencoded' } }); await ask('JSON', 'POST', '/open', { body: { a: 1 }, headers: { 'x-probe': 'yes' } })
  for (const [step, takes] of [['packed for who takes it so', 'gzip'], ['packed another way', 'br'], ['not packed', 'identity']]) { const got = await fetch(`${side.base}${F}/open?kind=long`, { headers: { 'accept-encoding': takes } }); side.note(step, { packed: got.headers.get('content-encoding'), length: (await got.text()).length }) }
  const large = Buffer.alloc(3_000_000, 7), said = await fetch(`${side.base}${F}/open?kind=hash`, { method: 'POST', body: large, headers: { 'content-type': 'application/octet-stream' } }); side.note('a large body', { status: said.status, body: await said.text() })
  { const begun = Date.now(), got = await fetch(`${side.base}${F}/open?kind=events`), times = []; for await (const part of got.body) times.push([Buffer.from(part).toString(), Date.now() - begun]); side.note('events come as they are made', { parts: times.map(([text]) => text), apart: times.at(-1)[1] - times[0][1] >= 10 }) }

  // ───────────── what one is told
  const headers = async (step, options) => { const { json } = await ask(null, 'GET', '/open?kind=headers', options), plain = (value) => value.replace(/(?<=^|, )(127\.0\.0\.1|192\.168\.\d+\.1|172\.\d+\.\d+\.1|10\.\d+\.\d+\.\d+)$/, '<ip>').replace(new RegExp(`^${OF_BOTH}00$`), '<port>'); side.note(step, Object.fromEntries(Object.entries(json).filter(([name]) => !NOT_TOLD.test(name)).map(([name, value]) => [name, plain(value)]))) }
  await headers('its headers, nobody asks', {}); await headers('its headers, by a public key', { as: 'anon' }); await headers('its headers, by the secret key', { as: 'service' }); await headers('its headers, a user', { as: signed({ sub: '7a1f3c52-5bd0-4c9b-9a3e-0b6f0c0a4d11' }) }); await headers('its headers, more', { headers: { 'x-own': '1', cookie: 'a=1; b=2', 'x-forwarded-for': '203.0.113.9', 'x-region': 'eu-west-1', referer: 'http://localhost:3000/a' } })
  await headers('its headers, a key in the token', { headers: { authorization: `Bearer ${side.anon}` } }); await headers('its headers, a key in both', { headers: { authorization: `Bearer ${side.anon}`, apikey: side.anon } })
  await ask('a key in the address', 'GET', `/open?kind=query&apikey=${side.anon}&a=1`)
  await ask('its environment', 'GET', '/open?kind=environment'); await ask('its region and its name', 'GET', '/open?kind=named')

  // ───────────── who may ask one which wants a token
  const now = Math.floor(Date.now() / 1000), sub = '7a1f3c52-5bd0-4c9b-9a3e-0b6f0c0a4d11', guarded = (step, headers, as = null) => ask(`guarded : ${step}`, 'GET', '/guarded', { as, headers })
  const bearer = (text) => ({ authorization: `Bearer ${text}` })
  await guarded('nobody', {}); await guarded('the public key', {}, 'anon'); await guarded('the secret key', {}, 'service'); await guarded('the older public key', { apikey: side.said.ANON_KEY }); await guarded('the older public key, as a token', bearer(side.said.ANON_KEY)); await guarded('the older secret key, as a token', bearer(side.said.SERVICE_ROLE_KEY))
  await guarded('the public key, as a token', bearer(side.anon)); await guarded('the public key, in both', { ...bearer(side.anon), apikey: side.anon }); await guarded('the secret key, as a token', bearer(side.service)); await guarded('a key of nobody', { apikey: 'sb_publishable_x' }); await guarded('a key of nobody, as a token', bearer('sb_publishable_x'))
  await guarded('a user', bearer(signed({ sub }))); await guarded('a user, by the secret of the project', bearer(token({ sub }, side.secret))); await guarded('a user, with the key', bearer(signed({ sub })), 'anon'); await guarded('a user, by another secret', bearer(token({ sub }, 'x'.repeat(40)))); await guarded('a user, over', bearer(signed({ sub, exp: now - 60 }))); await guarded('a user, over just now', bearer(signed({ sub, exp: now - 5 }))); await guarded('a user, by the secret, over', bearer(token({ sub, exp: now - 60 }, side.secret))); await guarded('a user, not yet', bearer(signed({ sub, nbf: now + 600 }))); await guarded('a user, without an end', bearer(signed({ sub, exp: undefined }))); await guarded('a user, without a role', bearer(signed({ sub, role: undefined }))); await guarded('a user, signed another way', bearer(token({ sub }, side.secret, { alg: 'HS512' }))); await guarded('a user, not signed', bearer(`${token({ sub }, side.secret, { alg: 'none' }).split('.').slice(0, 2).join('.')}.`)); await guarded('a user, by a key nobody knows', bearer(signed({ sub }, { kid: 'x' })))
  await guarded('no words', bearer('')); await guarded('one word', bearer('x')); await guarded('three words', bearer('a.b.c')); await guarded('small letters', { authorization: `bearer ${signed({ sub })}` }); await guarded('no scheme', { authorization: signed({ sub }) }); await guarded('another scheme', { authorization: 'Basic YTpi' }); await guarded('two spaces', { authorization: `Bearer  ${signed({ sub })}` }); await guarded('a wrong token, the right key', bearer('x'), 'anon')
  await ask('guarded : OPTIONS', 'OPTIONS', '/guarded'); await ask('guarded : a path below', 'GET', '/guarded/a', { as: 'anon' })

  // ───────────── what one finds around it
  const { json: probes = [] } = await ask('what is probed', 'GET', '/runtime')
  for (const probe of probes) await ask(`finds ${probe}`, 'GET', `/runtime?probe=${encodeURIComponent(probe)}`)
  for (const name of ['functions', 'own', 'own-jsonc']) await ask(`names of its imports : ${name}`, 'GET', `/maps-${name}`)

  // ───────────── ones which do not run
  // (One which serves nothing : Supabase waits 150 s for it, API Maker says at once that it does not start.)
  for (const name of ['broken-boot', 'broken-words']) await ask(name, 'GET', `/${name}`, { timed: true })

  // ───────────── one which goes on
  await ask('answers before it is done', 'POST', `/later?line=${run}`); side.note('nothing yet', await side.sql(`select count(*) from hooks.later where line = '${run}'`)); let done = '0'; for (let tries = 0; tries < 50 && done === '0'; tries++) { await pause(100); done = await side.sql(`select count(*) from hooks.later where line = '${run}'`) } side.note('done later', done)

  // ───────────── a WebSocket
  const talk = (step, path, protocols, says) => new Promise((ended) => {
    const heard = [], socket = new WebSocket(`${side.base.replace('http', 'ws')}${F}${path}`, protocols); socket.binaryType = 'arraybuffer'
    const over = setTimeout(() => socket.close(), 5000)
    socket.onopen = () => heard.push(`open ${socket.protocol}`); socket.onerror = () => heard.push('refused')
    socket.onmessage = ({ data }) => { heard.push(typeof data === 'string' ? data : `bytes ${Buffer.from(data).toString('hex')}`); const next = says.shift(); if (next !== undefined) socket.send(next) }
    socket.onclose = ({ code, reason, wasClean }) => { clearTimeout(over); side.note(step, [...heard, { code, reason, wasClean }]); ended() }
  })
  await talk('a WebSocket', '/talks', [], ['one', new Uint8Array([1, 2, 255]), 'bye']); await talk('a WebSocket with a protocol', '/talks', ['first', 'second'], ['bye']); await talk('a WebSocket of one which is none', '/open', [], []); await talk('a WebSocket of nobody', '/nobody', [], []); await talk('a WebSocket without a token', '/guarded', [], [])
  await ask('a WebSocket which is asked', 'GET', '/talks')
}
