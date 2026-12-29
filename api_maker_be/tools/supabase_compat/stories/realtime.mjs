// The channels of Realtime : what a client which speaks its protocol is sent, on each of its ways. Every scene has sockets and topics
// of its own, so that they run at the same time.
import http from 'node:http'
import { pause, sorted, steady, token } from '../side.mjs'

const V2 = '2.0.0', V1 = '1.0.0'

/** A frame of bytes as the client of Supabase reads it : a broadcast (kind 4). */
function read(bytes) {
  if (bytes[0] !== 4) return `bytes ${bytes.toString('hex')}`
  const [, topic, event, meta, json] = bytes
  let at = 5
  const take = (length) => bytes.subarray(at, (at += length)).toString('utf8')
  const parts = [take(topic), take(event), take(meta)], payload = bytes.subarray(at)
  return `binary ${parts[0]} ${parts[1]} ${parts[2] ? JSON.stringify(sorted(JSON.parse(parts[2]))) : '-'} ${json ? JSON.stringify(sorted(JSON.parse(payload.toString('utf8')))) : `bytes ${payload.toString('hex')}`}`
}

/** A broadcast as supabase-js 2.121 sends it (kind 3) : with a meta, and any payload. */
export function pushed(topic, event, payload, { ref = '9', joinRef = '1', meta = '' } = {}) {
  const json = !(payload instanceof Uint8Array), body = json ? Buffer.from(JSON.stringify(payload)) : Buffer.from(payload)
  const parts = [joinRef, ref, topic, event, typeof meta === 'string' ? meta : JSON.stringify(meta)].map((part) => Buffer.from(part))
  return Buffer.concat([Buffer.from([3, ...parts.map((part) => part.length), json ? 1 : 0]), ...parts, body])
}

class Client {
  constructor(side, vsn, key) {
    this.side = side; this.vsn = vsn; this.heard = []; this.ref = 0; this.ids = new Map()
    this.socket = new WebSocket(`${side.base.replace('http', 'ws')}/realtime/v1/websocket?apikey=${key}&vsn=${vsn}`)
    this.socket.binaryType = 'arraybuffer'
    this.socket.onmessage = ({ data }) => { this.heard.push(typeof data === 'string' ? data : read(Buffer.from(data))); this.last = Date.now() }
    this.socket.onclose = ({ code, reason }) => { this.heard.push(`closed ${code} ${reason}`); this.last = Date.now() }
    this.opened = new Promise((next, fail) => { this.socket.onopen = next; this.socket.onerror = () => fail(new Error('the socket did not open')) })
  }

  say(topic, event, payload, joinRef = '1') {
    const ref = String(++this.ref)
    this.socket.send(this.vsn === V1 ? JSON.stringify({ topic, event, payload, ref }) : JSON.stringify([joinRef, ref, topic, event, payload]))
    return ref
  }

  raw(bytes) { this.socket.send(bytes) }

  /** Waits until a message holds each of `what`, then until nothing came for a moment : what came, steady. */
  async hears(what = [], { most = 9000, quiet = 350 } = {}) {
    const until = Date.now() + most, wanted = [what].flat()
    while (Date.now() < until && !wanted.every((one) => this.heard.some((said) => said.includes(one)))) await pause(20)
    this.last ??= Date.now()
    while (Date.now() < until && Date.now() - this.last < quiet) await pause(20)
    const came = this.heard; this.heard = []; this.last = Date.now()
    // Each channel has a stream of its own : in which order the messages of two of them come says nothing.
    this.order = came
    return came.map((said) => steady(this.steady(said), this.side.run)).sort()
  }

  steady(said) {
    let text = said
    if (/^[[{]/.test(said)) text = JSON.stringify(sorted(JSON.parse(said)))
    // The ids of the bindings are hashes : the same place, the same id.
    return text.replace(/"id":(\d{4,})/g, (_, id) => `"id":"${this.known(id)}"`).replace(/"ids":\[([\d,]+)\]/g, (_, ids) => `"ids":[${ids.split(',').map((id) => this.known(id)).sort().join(',')}]`)
      .replace(/"(phx_ref|phx_ref_prev)":"[^"]*"/g, '"$1":"<ref>"').replace(/expired \d+ seconds/g, 'expired <n> seconds')
  }

  known(id) { if (!this.ids.has(id)) this.ids.set(id, `<binding ${this.ids.size + 1}>`); return this.ids.get(id) }

  close() { this.socket.onclose = null; this.socket.close() }
}

/** The answer to a request for a socket which is refused. */
const refused = (side, query, headers = {}) => new Promise((next) => {
  const asked = http.get(`${side.base}/realtime/v1/websocket${query}`, { headers: { connection: 'Upgrade', upgrade: 'websocket', 'sec-websocket-version': '13', 'sec-websocket-key': 'dGhlIHNhbXBsZSBub25jZQ==', ...headers } })
  asked.on('response', (got) => { let text = ''; got.on('data', (part) => { text += part }); got.on('end', () => next(`${got.statusCode} ${text}`)) })
  asked.on('upgrade', (got, socket) => { socket.destroy(); next(`${got.statusCode} upgraded`) })
  asked.on('error', (error) => next(`error ${error.message}`))
})

const ANN = '11111111-1111-4111-8111-111111111111', BEN = '22222222-2222-4222-8222-222222222222'

export default async function realtime(side) {
  const { run, secret } = side, ann = token({ sub: ANN }, secret), ben = token({ sub: BEN }, secret)
  const clients = []
  const client = async (vsn = V2, key = side.anon) => { const made = new Client(side, vsn, key); clients.push(made); await made.opened; return made }
  /** Asks the database, as its owner. */
  const sql = (text) => side.sql(text)
  const scenes = {
    async 'a socket'() {
      const good = `vsn=${V2}&apikey=${side.anon}`
      side.note('a socket, with a key', await refused(side, `?${good}`))
      side.note('a socket, the key of the server', await refused(side, `?vsn=${V2}&apikey=${side.service}`))
      side.note('a socket, no version', await refused(side, `?apikey=${side.anon}`))
      const one = await client()
      one.say('phoenix', 'heartbeat', {}, null); side.note('a heartbeat', await one.hears('phx_reply'))
      one.say(`realtime:never-${run}`, 'broadcast', { type: 'broadcast', event: 'x', payload: {} }); side.note('a message to a topic nobody joined', await one.hears('phx_reply'))
      one.say(`realtime:never-${run}`, 'phx_leave', {}); side.note('leave a topic nobody joined', await one.hears('phx_reply'))
      one.say(`other:${run}`, 'phx_join', {}); side.note('join a topic which is none of Realtime', await one.hears('phx_reply'))
      one.socket.send('no json'); one.socket.send('{"a":1}'); one.socket.send('[1,2]'); one.say('phoenix', 'heartbeat', {}, null); side.note('a heartbeat after nonsense', await one.hears('phx_reply'))
      one.socket.send(JSON.stringify([null, '77', 'phoenix', 'heartbeat', {}, 'more'])); side.note('a heartbeat with more parts', await one.hears('phx_reply'))
      const old = await client(V1)
      old.say('phoenix', 'heartbeat', {}); side.note('a heartbeat, 1.0.0', await old.hears('phx_reply'))
      old.say(`realtime:old-${run}`, 'phx_join', { config: { broadcast: { self: true } } }); side.note('join, 1.0.0', await old.hears('phx_reply'))
      old.say(`realtime:old-${run}`, 'broadcast', { type: 'broadcast', event: 'e', payload: { b: 2, a: 1 } }); side.note('hear oneself, 1.0.0', await old.hears('broadcast'))
      old.say(`realtime:old-${run}`, 'phx_leave', {}); side.note('leave, 1.0.0', await old.hears('phx_close'))
    },
    async 'joins'() {
      const configs = {
        'an empty config': {}, 'config null': null, 'config as text': 'x', 'flags as text': { private: 'false', broadcast: { self: 'True', ack: 'TRUE' } }, 'flags which are none': { private: 'x', broadcast: { self: 1, ack: 'yes' } }, 'broadcast as text': { broadcast: 'x' },
        'a presence key which is a number': { presence: { key: 5, enabled: true } }, 'a presence key which is an object': { presence: { key: {}, enabled: true } }, 'an empty presence key': { presence: { key: '', enabled: true } }, 'a presence key of 1025 bytes': { presence: { key: 'k'.repeat(1025), enabled: true } }, 'presence without a key': { presence: { enabled: true } },
        'an unknown part': { more: true, broadcast: { more: 1 } }, 'changes as an object': { postgres_changes: { event: '*' } }, 'changes null': { postgres_changes: null }, 'changes with a null': { postgres_changes: [null] },
        'replay on a public channel': { broadcast: { replay: { since: 0 } } }, 'replay as text': { broadcast: { replay: 'x' } },
      }
      await Promise.all(Object.entries(configs).map(async ([name, config], place) => {
        const one = await client(), topic = `realtime:join-${place}-${run}`
        one.say(topic, 'phx_join', config === undefined ? {} : { config }); side.note(`join, ${name}`, await one.hears('phx_reply'))
        one.say(topic, 'broadcast', { type: 'broadcast', event: 'e', payload: 1 }); one.say('phoenix', 'heartbeat', {}, null); side.note(`join, ${name}, then a broadcast`, await one.hears('"phoenix"'))
      }))
    },
    async 'the changes of the database'() {
      const base = `heard-${run}`, id = (n) => `${side.number}${n}`, team = (filter) => `team=eq.${run}${filter ? `,${filter}` : ''}`
      const channels = {}, all = { event: '*', schema: 'public', table: 'heard' }
      let joined = 0
      /** Joins a channel with bindings, and notes the answer when it is no usual one. */
      const listen = async (name, bindings, { vsn = V2, access_token, options, told = false } = {}) => {
        const topic = `realtime:${base}-${++joined}`, one = await client(vsn); channels[name] = one
        one.topic = topic; one.say(topic, 'phx_join', { config: { postgres_changes: bindings, ...(options ? { postgres_changes_options: options } : {}) }, access_token })
        const said = await one.hears(options ? 'phx_reply' : 'system', { most: 15000 }); if (told || !said.some((text) => text.includes('Subscribed to PostgreSQL'))) side.note(`changes, ${name}`, said)
      }
      const filters = {
        eq: 'points=eq.5', neq: 'points=neq.5', gt: 'points=gt.1', gte: 'points=gte.5', lt: 'points=lt.5', lte: 'points=lte.5', in: 'points=in.(1,10)', 'in, with quotes': 'title=in.("gamma, delta",Beta)', like: 'title=like.%a', ilike: 'title=ilike.b%', match: 'title=match.^a', imatch: 'title=imatch.^B', 'is true': 'done=is.true', 'is null': 'done=is.null', 'is unknown': 'done=is.unknown',
        isdistinct: 'price=isdistinct.1.5', 'not eq': 'points=not.eq.5', 'not in': 'title=not.in.(alpha)', 'not is null': 'price=not.is.null', 'a range': 'points=gt.1,points=lt.10', 'an enum': 'kind=eq.happy', 'a time': 'at=gt.2026-01-01T00:00:00Z', 'a text in quotes': 'title=eq."gamma, delta"', 'an empty text': 'title=eq.', 'a list': 'tags=eq.{x}', 'a number as text': 'price=eq.99.99',
      }
      const wrong = { 'an unknown column': 'nope=eq.1', 'a value of another type': 'points=eq.x', 'an unknown operator': 'points=foo.1', undefined: 'undefined', 'is what': 'done=is.x', 'in without parentheses': 'title=in.x', 'an empty part': 'points=eq.1,,points=eq.2', 'too many': `points=in.(${Array.from({ length: 101 }, (_, n) => n).join(',')})` }
      await Promise.all([
        ...Object.entries(filters).map(([name, filter]) => listen(`filter ${name}`, [{ ...all, filter: team(filter) }])),
        ...Object.entries(wrong).map(([name, filter]) => listen(`filter ${name}`, [{ ...all, filter }])),
        listen('each event', [{ ...all, filter: team() }], { told: true }), listen('each event, 1.0.0', [{ ...all, filter: team() }], { vsn: V1, told: true }), listen('inserts', [{ ...all, event: 'INSERT', filter: team() }]), listen('updates', [{ ...all, event: 'UPDATE', filter: team() }]), listen('deletes', [{ ...all, event: 'DELETE', filter: team() }]), listen('an event nobody knows', [{ ...all, event: 'TRUNCATE', filter: team() }]),
        listen('two bindings', [{ ...all, event: 'INSERT', filter: team('points=eq.5') }, { ...all, event: '*', filter: team() }]),
        listen('some columns', [{ ...all, filter: team(), select: ['title', 'points'] }]), listen('no columns', [{ ...all, filter: team(), select: [] }]), listen('a column which is not there', [{ ...all, select: ['nope'] }]), listen('columns as text', [{ ...all, select: 'title' }]), listen('columns of any table', [{ event: '*', schema: 'public', table: '*', select: ['title'] }]),
        listen('a table which is not there', [{ ...all, table: 'nope' }]), listen('a table which is not published', [{ event: '*', schema: 'probe', table: 'books' }]), listen('neither schema nor table', [{ event: '*' }]), listen('a filter null', [{ ...all, filter: null }]),
        listen('a name with an underscore', [{ event: '*', schema: 'public', table: 'item_1' }]), listen('a name with a wildcard', [{ event: '*', schema: 'public', table: 'item%' }]), listen('a name with a space', [{ event: '*', schema: 'public', table: 'Odd Name' }]),
        listen('waited for', [{ ...all, filter: team() }], { options: { wait: true }, told: true }), listen('waited for, not there', [{ ...all, table: 'nope' }], { options: { wait: true, timeout: 3000 } }),
        listen('mine, as Ann', [{ event: '*', schema: 'public', table: 'heard_mine' }], { access_token: ann }), listen('mine, as Ben', [{ event: '*', schema: 'public', table: 'heard_mine' }], { access_token: ben }), listen('mine, as nobody', [{ event: '*', schema: 'public', table: 'heard_mine' }]), listen('mine, as the server', [{ event: '*', schema: 'public', table: 'heard_mine' }], { access_token: side.said.SERVICE_ROLE_KEY }),
      ])
      const first = await client(V1), named = `realtime:public:heard:team=eq.${run}`; first.say(named, 'phx_join', { user_token: undefined }); channels['a topic which names the table'] = first; side.note('changes, a topic which names the table', await first.hears('system', { most: 15000 }))
      const step = async (name, text, { full = [], quiet = 900 } = {}) => {
        await sql(text); await pause(quiet)
        const heard = Object.entries(channels).map(([channel, one]) => { const came = one.heard; one.heard = []; return [channel, came] }).filter(([, came]) => came.length)
        const short = (said) => { const data = JSON.parse(said), change = Array.isArray(data) ? data[4] : data.payload, of = change.data ?? change; return `${of.type} ${of.table} ${of.record?.title ?? of.record?.note ?? of.record?.v ?? of.record?.id ?? '-'} <- ${of.old_record ? Object.keys(of.old_record).sort().join(',') : '-'}${of.errors ? ` ${of.errors}` : ''}` }
        side.note(`changes, ${name}`, Object.fromEntries(heard.map(([channel, came]) => [channel, full.includes(channel) ? came.map((said) => steady(channels[channel].steady(said), run)) : came.map(short)]).sort()))
      }
      const row = (n, ...values) => `(${id(n)}, '${run}', ${values.map((value) => value === null ? 'null' : typeof value === 'number' || typeof value === 'boolean' ? value : `'${String(value).replaceAll("'", "''")}'`).join(', ')})`
      await step('rows which are written', `insert into public.heard (id, team, title, points, price, done, at, info, tags, kind) values ${[row(1, 'alpha', 1, 1.5, true, '2026-01-01T00:00:00Z', '{"a":1}', '{x}', 'ok'), row(2, 'Beta', 5, null, false, null, null, null, null), row(3, 'gamma, delta', 10, 99.99, null, '2026-06-01T10:00:00+05:30', '[1,null]', '{"a b","c,d"}', 'happy'), row(4, null, null, null, null, null, null, null, null), row(5, '', -3, 0, true, null, '"x"', '{}', 'sad')].join(', ')}`, { full: ['each event', 'each event, 1.0.0', 'two bindings', 'some columns', 'no columns', 'a topic which names the table'] })
      await step('a row which is changed', `update public.heard set title = 'alpha 2', points = 5 where id = ${id(1)}`, { full: ['each event', 'some columns'] })
      await step('a row which goes', `delete from public.heard where id = ${id(2)}`, { full: ['each event', 'some columns', 'no columns'] })
      await step('a row of another team', `insert into public.heard (id, team, title) values (${id(9)}, 'other', 'not for us'); delete from public.heard where id = ${id(9)}`)
      await step('three writes at once', `begin; insert into public.heard (id, team, title) values (${id(6)}, '${run}', 'six'); update public.heard set title = 'seven' where id = ${id(6)}; delete from public.heard where id = ${id(6)}; commit`)
      await step('tables whose names are alike', `insert into public.item_1 values (1, 'a'); insert into public.items1 values (1, 'b'); insert into public."Odd Name" values (1, 'c')`)
      // (Who sees a change is looked up when it is read : each write waits for the one before.)
      for (const [name, text] of [['is written', `insert into public.heard_mine values (1, '${ANN}', 'of Ann')`], ['is changed', `update public.heard_mine set note = 'of Ann 2' where id = 1`], ['is given to another', `update public.heard_mine set owner = '${BEN}' where id = 1`], ['goes', 'delete from public.heard_mine where id = 1']]) await step(`the row of a person ${name}`, text, { full: ['mine, as Ann'] })
      const asBen = channels['mine, as Ann']; asBen.say(asBen.topic, 'access_token', { access_token: ben }); await pause(4000 /* Realtime takes it over in one to three seconds */); await step('rows of a person, once the token is another one', `insert into public.heard_mine values (2, '${BEN}', 'of Ben'); insert into public.heard_mine values (3, '${ANN}', 'of Ann')`)
      asBen.say(asBen.topic, 'phx_leave', {}); await asBen.hears('phx_close'); await step('after leaving', `insert into public.heard_mine values (4, '${BEN}', 'of Ben 2')`)
      await step('a long row', `insert into public.heard (id, team, title) values (${id(7)}, '${run}', repeat('x', 1100000))`)
      await sql(`delete from public.heard where team = '${run}'; delete from public.heard_mine; delete from public.item_1; delete from public.items1; delete from public."Odd Name"`)
    },
    async 'no topic'() {
      const one = await client(); one.say('realtime:', 'phx_join', { config: {} }); side.note('join a topic without a name', await one.hears('phx_reply'))
    },
    async 'joined twice'() {
      const one = await client(), topic = `realtime:twice-${run}`
      one.say(topic, 'phx_join', { config: {} }, '1'); await one.hears('phx_reply')
      one.say(topic, 'phx_join', { config: {} }, '2'); side.note('join once more', await one.hears(['phx_reply', 'phx_close']))
      one.say(topic, 'phx_leave', {}, '2'); side.note('leave after joining twice', await one.hears('phx_close'))
    },
    async 'tokens'() {
      const now = Math.floor(Date.now() / 1000), tokens = {
        'of a user': ann, 'which ended': token({ sub: ANN, exp: now - 100 }, secret), 'of another secret': token({ sub: ANN }, 'another secret which is long enough 0123456789'), 'which is no token': 'abc', 'of three parts of nonsense': 'a.b.c', 'without a role': token({ sub: ANN, role: undefined }, secret), 'without an end': token({ sub: ANN, exp: undefined }, secret),
        'of an unknown key': token({ sub: ANN }, secret, { kid: 'nobody', alg: 'ES256' }), 'without an algorithm': token({ sub: ANN }, secret, { alg: undefined }), 'of the algorithm none': token({ sub: ANN }, secret, { alg: 'none' }), 'which is a publishable key': side.anon, 'which is a key nobody has': 'sb_publishable_nobody', 'which is empty': '', 'which is a number': 5,
      }
      await Promise.all(Object.entries(tokens).map(async ([name, access_token], place) => {
        const one = await client(); one.say(`realtime:token-${place}-${run}`, 'phx_join', { config: {}, access_token }); side.note(`join with a token ${name}`, await one.hears('phx_reply'))
      }))
      const one = await client(); one.say(`realtime:token-user-${run}`, 'phx_join', { config: {}, user_token: 'abc' }); side.note('join with `user_token`', await one.hears('phx_reply'))
    },
    async 'private topics'() {
      for (const [name, topic, access_token, config] of [
        ['nobody may', `closed:${run}`, ann, {}], ['without a user', `room:${run}-1`, undefined, {}], ['a user may', `room:${run}-2`, ann, {}], ['a user may, with presence', `room:${run}-3`, ann, { presence: { enabled: true } }],
        ['only broadcasts, with presence', `hear-only:${run}-1`, ann, { presence: { enabled: true } }], ['only presence', `who:${run}-1`, ann, { presence: { enabled: true } }], ['only presence, not asked for', `who:${run}-2`, ann, {}],
        ['by a claim which fits', 'claim:red', token({ sub: ANN, app_metadata: { team: 'red' } }, secret), {}], ['by a claim which does not', 'claim:red', token({ sub: ANN, app_metadata: { team: 'blue' } }, secret), {}], ['the key of the server', `closed:${run}-s`, side.service, {}],
      ]) {
        const one = await client(); one.say(`realtime:${topic}`, 'phx_join', { config: { private: true, ...config }, access_token }); side.note(`a private topic, ${name}`, await one.hears('phx_reply', { quiet: 500 }))
      }
    },
    async 'broadcasts'() {
      const topic = `realtime:say-${run}`, [one, two, old] = await Promise.all([client(), client(), client(V1)])
      one.say(topic, 'phx_join', { config: { broadcast: { ack: true, self: false } } }); two.say(topic, 'phx_join', { config: {} }); old.say(topic, 'phx_join', { config: {} }); await Promise.all([one.hears('phx_reply'), two.hears('phx_reply'), old.hears('phx_reply')])
      const heard = async (name, wait = 'say-') => { const [a, b, c] = await Promise.all([one.hears('phx_reply'), two.hears(wait, { most: 1500 }), old.hears(wait, { most: 1500 })]); side.note(name, { one: a, two: b, old: c }) }
      one.say(topic, 'broadcast', { type: 'broadcast', event: 'text', payload: { b: 1, a: [1, null] } }); await heard('say as text')
      one.say(topic, 'broadcast', { event: 'x' }); await heard('say as text, no payload and no type')
      one.say(topic, 'broadcast', {}); await heard('say as text, nothing')
      one.raw(pushed(topic, 'cursor', { y: 1, x: 2 })); await heard('say in bytes')
      one.raw(pushed(topic, 'cursor', [1, 'two'])); await heard('say in bytes, a list')
      one.raw(pushed(topic, 'cursor', null)); await heard('say in bytes, null')
      one.raw(pushed(topic, 'file', new Uint8Array([1, 2, 255]))); await heard('say bytes')
      one.raw(pushed(topic, 'cursor', { a: 1 }, { meta: { mine: true } })); await heard('say in bytes, with a meta')
      one.raw(pushed(topic, 'cursor', { a: 1 }, { meta: { persist: true } })); await heard('say in bytes, to keep it, on a public topic')
      one.raw(pushed(topic, 'cursor', { a: 1 }, { meta: { persist: { ttl: 0 } } })); await heard('say in bytes, to keep it for no time, on a public topic')
      one.say(topic, 'nothing_known', { a: 1 }); one.say('phoenix', 'heartbeat', {}, null); side.note('an event nobody knows', await one.hears('"phoenix"'))
    },
    async 'broadcasts on private topics'() {
      const topic = `realtime:room:${run}-say`, [one, two] = await Promise.all([client(), client()])
      one.say(topic, 'phx_join', { config: { private: true, broadcast: { ack: true } }, access_token: ann }); two.say(topic, 'phx_join', { config: { private: true }, access_token: ben }); await Promise.all([one.hears('phx_reply'), two.hears('phx_reply')])
      one.raw(pushed(topic, 'cursor', { a: 1 })); side.note('say on a private topic', { one: await one.hears('phx_reply'), two: await two.hears('cursor') })
      one.say(topic, 'broadcast', { type: 'broadcast', event: 'text', payload: 1 }); side.note('say as text on a private topic', { one: await one.hears('phx_reply'), two: await two.hears('text') })
      for (const [name, persist] of [['', true], [' for a while', { ttl: 60 }], [' with no option', {}], [' for no time', { ttl: 0 }], [' for too long', { ttl: 300000 }], [' for a text', { ttl: '60' }], [' for a word', 'yes'], [' not at all', false]]) { one.raw(pushed(topic, 'kept', { persist }, { meta: { persist } })); side.note(`keep what is said${name}`, { one: await one.hears('phx_reply'), two: await two.hears('kept', { most: 1200 }) }) }
      const none = await client(), noKeep = `realtime:no-keep:${run}`, only = `realtime:hear-only:${run}-2`
      none.say(only, 'phx_join', { config: { private: true, broadcast: { ack: true } }, access_token: ann }); await none.hears('phx_reply'); none.raw(pushed(only, 'x', { a: 1 })); side.note('say where one may only hear', await none.hears('phx_reply'))
      none.say(noKeep, 'phx_join', { config: { private: true, broadcast: { ack: true } }, access_token: ann }, '5'); await none.hears('phx_reply'); none.raw(pushed(noKeep, 'x', { a: 1 }, { joinRef: '5' })); side.note('say where nothing is kept', await none.hears('phx_reply')); none.raw(pushed(noKeep, 'x', { a: 1 }, { joinRef: '5', meta: { persist: true } })); side.note('keep where nothing is kept', await none.hears('phx_reply'))
    },
    async 'who is there'() {
      const topic = `realtime:who-${run}`, [one, two] = await Promise.all([client(), client()])
      one.say(topic, 'phx_join', { config: { presence: { key: 'one', enabled: false } } }); two.say(topic, 'phx_join', { config: { presence: { key: 'two', enabled: true } } }); await one.hears('phx_reply'); side.note('presence at a join', await two.hears('presence_state'))
      const step = async (name, payload, wait = 'presence_diff') => { one.say(topic, 'presence', payload); side.note(name, { one: await one.hears('phx_reply'), two: await two.hears(wait, { most: 1500 }) }) }
      await step('track', { type: 'presence', event: 'track', payload: { name: 'One', at: 1 } })
      await step('track the same again', { type: 'presence', event: 'track', payload: { name: 'One', at: 1 } }, 'never')
      await step('track something else', { type: 'presence', event: 'TRACK', payload: { name: 'One', at: 2 } })
      await step('untrack', { type: 'presence', event: 'untrack' })
      const others = await client(), more = `realtime:who-more-${run}`
      others.say(more, 'phx_join', { config: { presence: { key: 'x', enabled: true } } }); await others.hears('phx_reply')
      for (const [name, payload] of [['track a text', { type: 'presence', event: 'track', payload: 'x' }], ['track nothing', { type: 'presence', event: 'track' }], ['an event of presence nobody knows', { type: 'presence', event: 'jump' }], ['presence without an event', { type: 'presence' }]]) { others.say(more, 'presence', payload); side.note(name, await others.hears('phx_reply')) }
    },
    async 'who is there, on private topics'() {
      const [one, two] = await Promise.all([client(), client()]), topic = `realtime:who:${run}-3`
      two.say(topic, 'phx_join', { config: { private: true, presence: { key: 'two', enabled: true } }, access_token: ben }); side.note('presence of a private topic, one who may only see', await two.hears('phx_reply'))
      one.say(topic, 'phx_join', { config: { private: true, presence: { key: 'one' } }, access_token: ann }); await one.hears('phx_reply'); one.say(topic, 'presence', { type: 'presence', event: 'track', payload: { a: 1 } }); side.note('track where one may not', { one: await one.hears('phx_reply'), two: await two.hears('never', { most: 700 }) })
      await side.ask('a broadcast to who may only see who is there', 'POST', '/realtime/v1/api/broadcast', { as: 'service', body: { messages: [{ topic: `who:${run}-3`, event: 'e', payload: { a: 1 }, private: true }] } }); side.note('who may only see who is there hears no broadcast', await two.hears('never', { most: 700 }))
      const [hears, tracks] = await Promise.all([client(), client()]), read = `realtime:hear-only:${run}-4`, room = `realtime:room:${run}-who`
      hears.say(read, 'phx_join', { config: { private: true, presence: { key: 'h', enabled: true } }, access_token: ann }); side.note('presence of a private topic, one who may only hear', await hears.hears('phx_reply'))
      tracks.say(room, 'phx_join', { config: { private: true, presence: { key: 't', enabled: true } }, access_token: ann }); await tracks.hears('presence_state'); tracks.say(room, 'presence', { type: 'presence', event: 'track', payload: { a: 1 } }); side.note('track on a private topic', await tracks.hears('presence_diff'))
    },
    async 'a new token'() {
      const topic = 'realtime:claim:green', of = (team) => token({ sub: ANN, app_metadata: { team } }, secret)
      const join = async () => { const one = await client(); one.say(topic, 'phx_join', { config: { private: true }, access_token: of('green') }); await one.hears('phx_reply'); return one }
      const [same, other, bad, ended, none, odd, key] = await Promise.all([1, 2, 3, 4, 5, 6, 7].map(join))
      const step = async (name, one, access_token) => { one.say(topic, 'access_token', { access_token }); one.say('phoenix', 'heartbeat', {}, null); side.note(`a new token ${name}`, await one.hears('"phoenix"')) }
      await Promise.all([step('of the same rights', same, token({ sub: ANN, app_metadata: { team: 'green' }, n: 1 }, secret)), step('without the right', other, of('red')), step('which is none', bad, 'abc'), step('which ended', ended, token({ sub: ANN, exp: 1000 }, secret)), step('null', none, null), step('which is a number', odd, 5), step('which is a key', key, side.anon)])
    },
    async 'a token which ends'() {
      const one = await client(), topic = `realtime:room:${run}-ends`, now = Math.floor(Date.now() / 1000)
      one.say(topic, 'phx_join', { config: { private: true }, access_token: token({ sub: ANN, exp: now + 3 }, secret) }); side.note('join with a token which ends soon', await one.hears('phx_reply')); side.note('the token of a channel ends', await one.hears('phx_close', { most: 8000 }))
      const open = await client(), other = `realtime:ends-${run}`; open.say(other, 'phx_join', { config: {}, access_token: token({ sub: ANN, exp: Math.floor(Date.now() / 1000) + 2 }, secret) }); await open.hears('phx_reply'); side.note('the token of a public channel ends', await open.hears('phx_close', { most: 8000 }))
    },
    async 'what was said before'() {
      const topic = `room:${run}-replay`
      for (let n = 1; n <= 5; n++) await sql(`select realtime.send(jsonb_build_object('n', ${n}), 'said', '${topic}', true)`)
      await sql(`select realtime.send_binary('\\x01ff'::bytea, 'bytes', '${topic}', true)`)
      const since = Date.now() - 60000
      await pause(1000 /* what was just written still comes as it is said */)
      await Promise.all(Object.entries({ 'from the beginning': { since: 0 }, 'the last two': { since, limit: 2 }, 'more than there may be': { since, limit: 1000 }, 'none': { since, limit: 0 }, 'without a time': {}, 'later than all': { since: Date.now() + 60000 }, 'since a text': { since: 'x' }, 'since long ago': { since: -5 } }).map(async ([name, replay]) => {
        const one = await client(); one.say(`realtime:${topic}`, 'phx_join', { config: { private: true, broadcast: { replay } }, access_token: ann }); side.note(`what was said before, ${name}`, await one.hears('phx_reply', { quiet: 900 }))
        if (name === 'from the beginning') side.note('what was said before, in its order', one.order.map((said) => /"n":(\d)/.exec(said)?.[1] ?? '-').join(' '))
      }))
      const old = await client(V1); old.say(`realtime:${topic}`, 'phx_join', { config: { private: true, broadcast: { replay: { since } } }, access_token: ann }); side.note('what was said before, 1.0.0', await old.hears('phx_reply', { quiet: 900 }))
      const sees = await client(); sees.say(`realtime:who:${run}-r`, 'phx_join', { config: { private: true, presence: { enabled: true }, broadcast: { replay: { since } } }, access_token: ann }); side.note('what was said before, to who may not hear', await sees.hears('phx_reply'))
    },
    async 'the database speaks'() {
      const topic = `room:${run}-db`, open = `db-${run}`, [hears, old, everybody] = await Promise.all([client(), client(V1), client()])
      hears.say(`realtime:${topic}`, 'phx_join', { config: { private: true, broadcast: { replication_ready: true } }, access_token: ann }); side.note('told that the database is heard', await hears.hears(['phx_reply', 'system']))
      old.say(`realtime:${topic}`, 'phx_join', { config: { private: true, broadcast: { replication_ready: true } }, access_token: ann }); everybody.say(`realtime:${open}`, 'phx_join', { config: { broadcast: { replication_ready: 'true' } } }); await old.hears('system'); await everybody.hears('system')
      const step = async (name, text, wait = '"n":') => { await sql(text); side.note(name, { hears: await hears.hears(wait, { most: 4000 }), old: await old.hears(wait, { most: 1500 }) }) }
      await step('the database says an object', `select realtime.send('{"n":1,"a":[1,2]}'::jsonb, 'ev', '${topic}', true)`)
      await step('the database says a list', `select realtime.send('[{"n":1}]'::jsonb, 'ev', '${topic}', true)`)
      await step('the database says a text', `select realtime.send('"x"'::jsonb, 'ev', '${topic}', true)`, '"ev"')
      await step('the database says bytes', `select realtime.send_binary('\\x0001feff'::bytea, 'raw', '${topic}', true)`, 'raw')
      await sql(`select realtime.send('{"n":2}'::jsonb, 'ev', '${open}', false)`); side.note('the database says something to everybody', await everybody.hears('"n":'))
      await sql(`select realtime.broadcast_changes('${topic}', 'INSERT', 'INSERT', 'heard', 'public', null, null)`); side.note('the database says a change', await hears.hears('never', { most: 1200 }))
    },
    async 'over http'() {
      const topic = `http-${run}`, [hears, old, mine] = await Promise.all([client(), client(V1), client()])
      hears.say(`realtime:${topic}`, 'phx_join', { config: {} }); old.say(`realtime:${topic}`, 'phx_join', { config: {} }); mine.say(`realtime:room:${topic}`, 'phx_join', { config: { private: true }, access_token: ann }); await Promise.all([hears.hears('phx_reply'), old.hears('phx_reply'), mine.hears('phx_reply')])
      const all = '/realtime/v1/api/broadcast', keep = ['content-type', 'access-control-allow-origin']
      const message = { topic, event: 'e', payload: { n: 1 } }
      for (const [name, body] of [['one', { messages: [message] }], ['nothing', {}], ['no list', { messages: 'x' }], ['an empty list', { messages: [] }], ['no topic', { messages: [{ event: 'e', payload: {} }] }], ['no event', { messages: [{ topic, payload: {} }] }], ['no payload', { messages: [{ topic, event: 'e' }] }], ['a payload which is no object', { messages: [{ topic, event: 'e', payload: 'x' }] }], ['one good and one bad', { messages: [message, { topic }] }], ['private without a right', { messages: [{ ...message, private: true }] }], ['private as text', { messages: [{ ...message, private: 'x' }] }], ['a text in the list', { messages: ['x'] }], ['no json', 'x'], ['a list', []]]) { await side.ask(`broadcasts over http, ${name}`, 'POST', all, { body, keep }); side.note(`broadcasts over http, ${name}, heard`, await hears.hears('"n":', { most: name.startsWith('one') ? 2000 : 250, quiet: 100 })) }
      await side.ask('broadcasts over http, no key', 'POST', all, { as: null, body: { messages: [message] } }); await side.ask('broadcasts over http, a token which is none', 'POST', all, { as: 'abc', body: { messages: [message] } }); await side.ask('broadcasts over http, read', 'GET', all)
      await hears.hears([], { quiet: 200 }); await old.hears([], { quiet: 200 })
      const one = (where, event = 'e', more = '') => `/realtime/v1/api/broadcast/${encodeURIComponent(where)}/events/${encodeURIComponent(event)}${more}`
      for (const [name, body] of [['an object', { n: 1 }], ['a list', [1]], ['a text', '"x"'], ['null', 'null'], ['a number', '5'], ['nothing', '']]) { await side.ask(`one broadcast over http, ${name}`, 'POST', one(topic, 'ev ent/1'), { body, keep, headers: { 'content-type': 'application/json' } }); side.note(`one broadcast over http, ${name}, heard`, { hears: await hears.hears('ev ent', { most: 1500 }), old: await old.hears('ev ent', { most: 800 }) }) }
      await side.ask('one broadcast over http, bytes', 'POST', one(topic), { body: new Uint8Array([1, 254]), headers: { 'content-type': 'application/octet-stream' } }); side.note('one broadcast over http, bytes, heard', { hears: await hears.hears(' e ', { most: 1500 }), old: await old.hears('never', { most: 400 }) })
      for (const [name, options] of [['no type', { body: 'x', headers: { 'content-type': '' } }], ['another type', { body: 'x', headers: { 'content-type': 'text/plain' } }], ['bad json', { body: '{', headers: { 'content-type': 'application/json' } }], ['no key', { body: {}, as: null }], ['a token which is none', { body: {}, as: 'abc' }]]) await side.ask(`one broadcast over http, ${name}`, 'POST', one(topic), options)
      await side.ask('one broadcast over http, read', 'GET', one(topic)); await side.ask('one broadcast over http, private, no right', 'POST', one(`room:${topic}`, 'e', '?private=true'), { body: { n: 1 } })
      await side.ask('one broadcast over http, private', 'POST', one(`room:${topic}`, 'e', '?private=true'), { body: { n: 1 }, as: ann }); side.note('one broadcast over http, private, heard', await mine.hears('"n":'))
      for (const [name, more] of [['kept', '&persist=true'], ['kept for a while', '&persist[ttl]=60'], ['kept for no time', '&persist[ttl]=0'], ['kept for a word', '&persist=yes']]) await side.ask(`one broadcast over http, ${name}`, 'POST', one(`room:${topic}`, name, `?private=true${more}`), { body: { n: 2 }, as: ann })
      await side.ask('one broadcast over http, kept, on a public topic', 'POST', one(topic, 'e', '?persist=true'), { body: { n: 1 } })
      await pause(400); const again = await client(); again.say(`realtime:room:${topic}`, 'phx_join', { config: { private: true, broadcast: { replay: { since: 0 } } }, access_token: ann }); side.note('what was kept over http is said again', await again.hears('phx_reply', { quiet: 900 }))
      await side.ask('ping', 'GET', '/realtime/v1/api/ping'); await side.ask('ping, no key', 'GET', '/realtime/v1/api/ping', { as: null }); await side.ask('an address of Realtime which is not there', 'GET', '/realtime/v1/api/nope')
    },
  }
  await Promise.all(Object.entries(scenes).map(async ([name, scene]) => { try { await scene() } catch (error) { side.note(`the scene « ${name} »`, `it broke : ${error.stack}`) } }))
  for (const one of clients) one.close()
}
