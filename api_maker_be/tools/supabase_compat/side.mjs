// What the stories of the comparison share : a side which is asked (Supabase, or the engine), what it answered with everything which is
// new at each run taken out, and tokens of the project's secret.
import { spawn } from 'node:child_process'
import { createHmac, createPrivateKey, sign } from 'node:crypto'
import { existsSync, readFileSync } from 'node:fs'
import { STATUS_CODES } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { statement } from './kit/asked.mjs'
import { OF_BOTH, own, port, PROJECT } from './place.mjs'

export const dir = process.env.AM_COMPAT_DIR ?? join(process.env.TMPDIR ?? tmpdir(), own('am-supabase-compat'))

/** What a side's command said of itself (`supabase.sh`, `engine.sh`) : its addresses and keys. */
export function about(side) {
  const file = join(dir, `${side}.json`)
  if (!existsSync(file)) throw new Error(`${file} is not there : start this side first (${side}.sh up)`)
  return JSON.parse(readFileSync(file, 'utf8'))
}

const base64url = (value) => Buffer.from(value).toString('base64url')

/** A token signed with the secret of the project. */
export function token(claims, secret, header = {}) {
  const now = Math.floor(Date.now() / 1000)
  const all = { aud: 'authenticated', role: 'authenticated', iat: now, exp: now + 3600, ...claims }
  const text = `${base64url(JSON.stringify({ alg: 'HS256', typ: 'JWT', ...header }))}.${base64url(JSON.stringify(Object.fromEntries(Object.entries(all).filter(([, value]) => value !== undefined))))}`
  return `${text}.${createHmac('sha256', secret).update(text).digest('base64url')}`
}

/** A token signed with the signing key of the project (`signing_keys_path`), as its Auth signs them. */
export function signed(claims, header = {}) {
  const [jwk] = JSON.parse(readFileSync(new URL('project/supabase/signing_keys.json', import.meta.url), 'utf8'))
  const text = token(claims, '', { alg: jwk.alg, kid: jwk.kid, ...header }).split('.').slice(0, 2).join('.')
  return `${text}.${sign('sha256', Buffer.from(text), { key: createPrivateKey({ key: jwk, format: 'jwk' }), dsaEncoding: 'ieee-p1363' }).toString('base64url')}`
}

const UUID = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g
/** A number of a run, for the ids of rows : nine digits. `steady` never takes a digit of a phone for one of the run : the third is
 * always 9, which no phone of a story has before its last six digits. The first two are 21 to 54 : what a story writes before its last
 * seven digits is none of them, neither the end of a phone (1555, 1666, 1777, 1888, 1999) nor somebody else's number at a provider
 * (11 to 15, 20 in auth_providers). */
export const numberOf = (run) => { const all = parseInt(run.slice(1), 36); return `${(all % 34) + 21}9${String(Math.floor(all / 60) % 1000000).padStart(6, '0')}` }

const HOSTS = new RegExp(`127\\.0\\.0\\.1(:|%3A)${OF_BOTH}00`, 'g'), PROVIDER = new RegExp(`(host\\.docker\\.internal|127\\.0\\.0\\.1)(:|%3A)${port(600)}`, 'g')
/** A text without what is new at each run, and without where the engine stands. */
export function steady(text, run) {
  return text
    .replaceAll(run, '<run>')
    // (Phones and ids are made of the whole number, or of its last seven or six digits.)
    .replaceAll(numberOf(run), '<number>').replaceAll(numberOf(run).slice(-7), '<number>').replaceAll(numberOf(run).slice(-6), '<number>')
    .replaceAll(PROJECT, 'am-compat').replace(HOSTS, '<host>').replace(PROVIDER, '<provider>')
    .replace(/eyJ[\w-]+\.[\w-]+\.[\w-]*/g, '<jwt>')
    .replace(UUID, '<uuid>')
    .replace(/(\\?")(iat|exp|auth_time|updated_at|timestamp)\1: ?\d{10}(?!\d)/g, '$1$2$1:<n>')
    .replace(/\d{4}-\d\d-\d\d[T ]\d\d:\d\d:\d\d(\.\d+)?(Z|[+-]\d\d(:?\d\d)?)?/g, '<time>')
}

/** A JSON value with the fields of every object in the order of their names. */
export const sorted = (value) =>
  Array.isArray(value) ? value.map(sorted) : value && typeof value === 'object' ? Object.fromEntries(Object.keys(value).sort().map((key) => [key, sorted(value[key])])) : value

/** Pauses for some milliseconds. */
export const pause = (time) => new Promise((next) => setTimeout(next, time))

/** The database of a side, asked by its own `psql` in its container : one statement after the other. */
class Database {
  constructor(container, user) {
    this.program = spawn('docker', ['exec', '-i', container, 'psql', '-h', '127.0.0.1', '-U', user, '-d', 'postgres', '-qtA', '-F', '|'], { stdio: ['pipe', 'pipe', 'inherit'] })
    this.waiting = []; this.text = ''
    this.program.stdout.on('data', (part) => {
      this.text += part
      for (let end; this.waiting.length && (end = this.text.indexOf('\u0001\n')) >= 0; ) { this.waiting.shift()(this.text.slice(0, end).trimEnd()); this.text = this.text.slice(end + 2) }
    })
  }

  ask(text) { return new Promise((next) => { this.waiting.push(next); this.program.stdin.write(`${text.trim().replace(/;$/, '')};\n\\echo \u0001\n`) }) }

  close() { this.program.stdin.end() }
}

/** One side while it is told a story : what it is, and the steps it answered. */
export class Side {
  constructor(name, run) {
    const said = about(name)
    Object.assign(this, { name, run, number: numberOf(run), said, steps: [], base: said.API_URL, secret: said.JWT_SECRET, anon: said.PUBLISHABLE_KEY, service: said.SECRET_KEY })
  }

  /** Asks the database, as its owner (`postgres`) : the rows as text, their values split by `|`. */
  sql(text, user = 'postgres') {
    statement(text)
    this.databases ??= {}
    this.databases[user] ??= new Database(this.name === 'supabase' ? 'supabase_db_am-compat' : `am-db-${PROJECT}`, user)
    return this.databases[user].ask(text)
  }

  /** The database is made again : what is asked next goes to the new one. */
  forget() { this.close(); this.databases = {} }

  /** Removes the buckets this run made, with their files (`all` : every one which the settings do not make) : a story which lists what is there
   * finds what it made itself. */
  async forgetBuckets(all = false) {
    const ask = (method, path) => this.ask(null, method, `/storage/v1/bucket${path}`, { as: 'service', ...(method === 'GET' ? {} : { body: {} }) })
    // (A side which was started again closed the connections of before : the first request may find one.)
    const { json } = await ask('GET', '?limit=10000').catch(() => ask('GET', '?limit=10000'))
    for (const { id } of Array.isArray(json) ? json : []) {
      if (all ? id === 'from-settings' : !id.includes(this.run)) continue
      await ask('POST', `/${encodeURIComponent(id)}/empty`)
      // (It is emptied by the by : it can go a moment later.)
      for (let tries = 0; tries < 50 && (await ask('DELETE', `/${encodeURIComponent(id)}`)).status !== 200; tries++) await pause(100)
    }
  }

  /** The story ended. */
  close() { for (const database of Object.values(this.databases ?? {})) database.close() }

  /** Notes what a step answered : a text, or anything which JSON writes. */
  note(step, answer) {
    if (this.steps.some((one) => one.step === step)) throw new Error(`the step « ${step} » is told twice`)
    this.steps.push({ step, answer: steady(typeof answer === 'string' ? answer : JSON.stringify(answer), this.run) })
  }

  /**
   * Asks an address. `as` : `anon`, `service`, a token, or null for no key at all. The step is noted, the answer given back.
   * `keep` : the headers which count, `sort` : the order of the names of the answer does not count, `shape` : what is noted of it.
   * The words beside the status are noted where they are not the usual ones (`reason`) : postgrest-js hands them on as `statusText`.
   */
  async ask(step, method, path, { body, as = 'anon', headers = {}, keep = [], sort = false, shape = (said) => said } = {}) {
    const all = { ...(as === null ? {} : { apikey: as === 'service' ? this.service : this.anon }), ...headers }
    if (as !== null && as !== 'anon' && as !== 'service') all.authorization = `Bearer ${as}`
    const given = body === undefined || typeof body === 'string' || body instanceof Uint8Array || body instanceof FormData ? body : JSON.stringify(body)
    if (given !== undefined && !(given instanceof FormData) && !Object.keys(all).some((name) => name.toLowerCase() === 'content-type')) all['content-type'] = 'application/json'
    const got = await fetch(`${this.base}${path}`, { method, headers: all, body: given, redirect: 'manual' })
    const bytes = Buffer.from(await got.arrayBuffer()), text = bytes.toString('utf8')
    let json
    try { json = JSON.parse(text) } catch { /* no JSON */ }
    const told = json === undefined ? (text.includes('\ufffd') ? `bytes ${bytes.toString('hex').slice(0, 400)}` : text) : sort ? sorted(json) : json
    const kept = keep.map((name) => [name, got.headers.get(name)]).filter(([, value]) => value !== null)
    if (step) this.note(step, { status: got.status, ...(got.statusText === STATUS_CODES[got.status] ? {} : { reason: got.statusText }), body: shape(told), ...Object.fromEntries(kept) })
    return { status: got.status, json, text, headers: got.headers }
  }
}
