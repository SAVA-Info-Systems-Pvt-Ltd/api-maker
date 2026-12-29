// What the stories of Auth share : people who sign up on a side, codes of an authenticator app, and answers without what is new
// at each run.
import { createHmac } from 'node:crypto'
import { port } from '../place.mjs'

/** The code an authenticator app shows now for a secret (`after` : so many times 30 seconds later). */
export function totp(secret, after = 0) {
  const letters = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'
  const bits = [...secret.replace(/=+$/, '')].map((letter) => letters.indexOf(letter).toString(2).padStart(5, '0')).join('')
  const count = Buffer.alloc(8)
  count.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30000) + after))
  const hash = createHmac('sha1', Buffer.from(bits.match(/.{8}/g).map((byte) => parseInt(byte, 2)))).update(count).digest(), at = hash[19] & 15
  return String((hash.readUInt32BE(at) & 0x7fffffff) % 1e6).padStart(6, '0')
}

const sorted = (value) => (Array.isArray(value) ? value.map(sorted) : value && typeof value === 'object' ? Object.fromEntries(Object.keys(value).sort().map((key) => [key, sorted(value[key])])) : value)
const SECRET = /^(refresh_token|provider_refresh_token|qr_code|secret|uri|email_otp|hashed_token|challenge|csrf|totp_secret|client_secret|codes|recovery_codes|authorization_id)$/
/** What a token says which counts, without its times and ids. */
export function claims(token) {
  try {
    const { alg, typ } = JSON.parse(Buffer.from(token.split('.')[0], 'base64url')), said = JSON.parse(Buffer.from(token.split('.')[1], 'base64url'))
    const own = { ...said, amr: said.amr?.map(({ method, provider }) => [method, provider]).sort(), exp: said.exp - said.iat, iat: 0 }
    return { alg, typ, ...own }
  } catch { return token }
}

/** A value of an answer without what is new at each run. (The identities and factors of a user come in the order the database finds them.) */
export function steady(value, key = '') {
  const named = (one) => `${one.provider ?? one.factor_type} ${one.friendly_name ?? ''} ${one.provider ? one.id : ''}`
  if ((key === 'identities' || key === 'factors') && Array.isArray(value)) value = [...value].sort((a, b) => (named(a) < named(b) ? -1 : 1))
  // (Keys of P-521, `-36`, are asked for by Supabase alone : no authenticator makes one where it may make another.)
  if (key === 'pubKeyCredParams' || key === 'credParams') value = value.filter?.(({ alg }) => alg !== -36) ?? value
  if (Array.isArray(value)) return SECRET.test(key) ? `<${key}>` : value.map((one) => steady(one, key))
  if (value && typeof value === 'object') return Object.fromEntries(Object.entries(value).map(([name, one]) => [name, steady(one, name)]))
  if (/^(expires_at|expires_in|timestamp|iat|exp)$/.test(key)) return typeof value === 'number' ? '<n>' : value
  if (typeof value !== 'string') return value
  if (/^(access_token|id_token)$/.test(key) && value.startsWith('eyJ')) return claims(value)
  if ((SECRET.test(key) || key === 'ip_address') && value) return `<${key}>`
  // Bytes in Base64 : a credential, a signature, the handle of a user.
  if (/^(?=.*[a-z])(?=.*[A-Z])[\w+/-]{22,}={0,2}$/.test(value)) return '<bytes>'
  return textOf(value)
}

/** A text (an address, a message) without what is new at each run. */
export const textOf = (text) => text
  .replace(/([?&#](?:state|token|token_hash|code|code_challenge|refresh_token|challenge|authorization_id)=)[^&"#]+/g, '$1<…>')
  .replace(/eyJ[\w-]+\.[\w-]+\.[\w-]*/g, (jwt) => JSON.stringify(claims(jwt))).replace(/eyJ[\w-]+(\.[\w-]*)*$/, '<the start of a token>')
  .replace(/expires_(at|in)=\d+/g, 'expires_$1=<n>').replace(/after \d+ seconds?/g, 'after <n> seconds').replace(/(pkce_)?[0-9a-f]{56}/g, '<hash>')

/** Auth of a side : asks it, notes what it says. `people` : the sessions of who signed in, by a name ; `location` : where the last answer sent the browser. */
export class Auth {
  constructor(side) { Object.assign(this, { side, people: {} }) }

  mail(name) { return `${name}-${this.side.run}@example.com` }

  /** `as` : a name of `people`, `anon`, `service`, or a token. A step without a name is not noted. */
  async ask(step, method, path, body, as = 'anon', headers = {}) {
    this.since ??= await this.side.sql('select clock_timestamp()')
    this.began ??= await this.side.sql('select coalesce(max(id), 0) from hooks.heard')
    const token = this.people[as]?.access_token ?? as
    const got = await this.side.ask(null, method, `/auth/v1${path}`, { body, as: token, headers: { 'x-supabase-api-version': '2024-01-01', ...headers } })
    const location = (this.location = got.headers.get('location'))
    if (step) {
      // (The page of a redirect is a link to where it sends : what counts of it is the rest.)
      const link = location && `<a href="${location.replaceAll('&', '&amp;').replaceAll("'", '&#39;').replaceAll('"', '&#34;').replaceAll('<', '&lt;').replaceAll('>', '&gt;')}">`
      const said = got.json !== undefined ? steady(got.json) : link && got.text.startsWith(link) ? `<the link>${got.text.slice(link.length).split('\n')[0]}` : textOf(got.text.split('\n')[0].slice(0, 300))
      this.side.note(step, { status: got.status, body: said, ...(location ? { location: textOf(location) } : {}) })
    }
    return got.json ?? got.text
  }

  /**
   * The mail an address got last, noted. Gives what it says : its `code`, the `hash` and the `link` of it. `none` : there must be
   * no mail which was not read yet.
   */
  async letter(step, to, { none = false } = {}) {
    const from = `http://127.0.0.1:${this.side.name === 'supabase' ? 21402 : port(502)}/api/v1`
    this.read ??= new Set()
    let found
    for (const end = Date.now() + (none ? 600 : 5000); !found && Date.now() < end; ) {
      const { messages = [] } = await (await fetch(`${from}/search?query=${encodeURIComponent(`to:"${to}"`)}`)).json()
      found = messages.filter((one) => !this.read.has(one.ID)).sort((a, b) => (a.Created < b.Created ? -1 : 1))[0]
      if (!found) await new Promise((next) => setTimeout(next, 60))
    }
    if (!found) { if (step) this.side.note(step, 'no mail'); return {} }
    this.read.add(found.ID)
    const { Subject, HTML, From, To } = await (await fetch(`${from}/message/${found.ID}`)).json()
    // (Every mail of API Maker shows the code beside its link ; two of Supabase's own templates do not.)
    const of = (one) => `${one.Name} <${one.Address}>`, plain = (text) => textOf(text).replace(/\b\d{6}\b/g, '<code>').replace('\n<p>Or enter this code: <code></p>', '')
    if (step) { this.side.note(step, { from: of(From), to: To.map(of), subject: plain(Subject) }); this.side.note(`${step}, its page`, plain(HTML.replaceAll('\r\n', '\n').trimEnd())) }
    const link = HTML.match(/https?:[^"'<> ]*\/verify\?[^"'<> ]*/)?.[0].replaceAll('&amp;', '&')
    return { subject: Subject, html: HTML, code: HTML.match(/\b\d{6}\b/)?.[0], link, hash: link?.match(/token=([^&]+)/)?.[1] }
  }

  /** The code which was sent to a phone last. */
  async codeOf(phone) {
    return this.side.sql(`select event->'sms'->>'otp' from hooks.heard where hook = 'send_sms' and '${phone}' in (event->'sms'->>'phone', event->'user'->>'phone', event->'user'->>'new_phone') order by id desc limit 1`)
  }

  /** What a hook was told since it was asked last, noted. */
  async heard(step, hook) {
    this.last ??= {}
    this.began ??= await this.side.sql('select coalesce(max(id), 0) from hooks.heard')
    const rows = (await this.side.sql(`select id || ' ' || event::text from hooks.heard where hook = '${hook}' and id > ${this.last[hook] ?? this.began ?? 0} order by id`)).split('\n').filter(Boolean)
    const events = rows.map((row) => { const at = row.indexOf(' '); this.last[hook] = row.slice(0, at); return JSON.parse(row.slice(at + 1)) })
    // (API Maker tells the text of an SMS too, and the mails, ready to be sent.)
    const code = (text) => (/^\d{6}$/.test(text) ? '<code>' : text), plain = ({ text, mails, ...said }) => Object.fromEntries(Object.entries(said).map(([name, value]) => [name, code(value)]))
    if (step) this.side.note(step, events.map((event) => steady({ ...event, ...(event.sms ? { sms: plain(event.sms) } : {}), ...(event.email_data ? { email_data: plain(event.email_data) } : {}) })))
    return events
  }

  /** What was noted in the log of Auth (`auth.audit_log_entries`) since it was asked last. */
  async log(step) {
    const rows = await this.side.sql(`select json_build_object('at', created_at, 'payload', payload, 'address', ip_address <> '', 'instance', instance_id)::text from auth.audit_log_entries where created_at > '${this.since}' order by created_at, id`)
    const entries = rows.split('\n').filter(Boolean).map((row) => { const { at, ...entry } = JSON.parse(row); this.since = at; return entry })
    if (step) this.side.note(step, entries)
    return entries
  }

  /** Somebody new, signed in. */
  async signUp(name, more = {}) { return (this.people[name] = await this.ask(null, 'POST', '/signup', { email: this.mail(name), password: PASSWORD, ...more })) }
}

export const PASSWORD = 'Sample-Passw0rd!'
