// What the stories asked : each request, message, statement and command, in a short form. `run.mjs --record` keeps it beside the answers
// (recorded/asked.json), and `surface.mjs` holds the lists of crates/am-supabase/surface against it : a line which says `same` is one a
// story asked both sides.
import http from 'node:http'
import { syncBuiltinESMExports } from 'node:module'

export const asked = new Set()
let run = 'no run yet'
/** The id of the run which begins : it stands in many addresses. */
export const begins = (id) => { run = id; asked.clear() }
const HEADERS = ['prefer', 'accept', 'content-type', 'accept-profile', 'content-profile', 'range', 'range-unit', 'apikey', 'authorization', 'x-region', 'x-amz-tagging', 'x-amz-copy-source']
const OF_ONE = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g

/** The parameters whose names or values make another request of an address : the kind of a token, what S3 is asked for. */
function kindOf(path, query) {
  if (path === '/auth/v1/token') return query.get('grant_type') ? `?grant_type=${query.get('grant_type')}` : ''
  if (path.startsWith('/storage/v1/s3')) { const names = [...query.keys()].filter((name) => /^(location|versioning|lifecycle|uploads|uploadId|partNumber|list-type|attributes|tagging|delete)$/.test(name)).sort(); return names.length ? `?${names.join('&')}` : '' }
  if (path.endsWith('/websocket')) return query.get('vsn') ? `?vsn=${query.get('vsn')}` : ''
  return ''
}

function request(method, address, headers = {}) {
  const { pathname, searchParams } = new URL(address, 'http://x')
  if (!/^\/(rest|auth|storage|realtime|functions|graphql)\/v1/.test(pathname)) return
  // (An address as the lists write it has its ids, and what is new in each run, as one word.)
  const service = pathname.split('/')[1], path = pathname.replace(OF_ONE, '<uuid>').replaceAll(run, '<run>')
  asked.add(`${method.toUpperCase()} ${path.length > 160 ? `${path.slice(0, 160)}…` : path}${kindOf(pathname, searchParams)}`)
  const all = headers instanceof Headers ? Object.fromEntries(headers) : headers
  for (const [name, value] of Object.entries(all)) {
    const low = name.toLowerCase()
    if (!HEADERS.includes(low)) continue
    const said = /^(apikey|authorization|range|x-amz-copy-source)$/.test(low) ? '…' : String(value).replace(/boundary=.*/, 'boundary=…').slice(0, 120)
    for (const part of low === 'prefer' ? said.split(',') : [said]) asked.add(`${service} ${low}: ${part.trim()}`)
  }
}

/** A message of a WebSocket of Realtime : its event, what its join is set to, and the filters of the changes it hears. */
function message(data) {
  if (typeof data !== 'string') { asked.add('message broadcast (binary)'); return }
  let said
  try { said = JSON.parse(data) } catch { return }
  const [event, payload] = Array.isArray(said) ? [said[3], said[4]] : [said.event, said.payload]
  asked.add(`message ${event}${event === 'presence' ? ` ${payload?.event}` : ''}`)
  const config = event === 'phx_join' ? payload?.config ?? {} : {}
  for (const [name, value] of Object.entries(config)) {
    asked.add(`config ${name}`)
    if (value && typeof value === 'object' && !Array.isArray(value)) for (const part of Object.keys(value)) asked.add(`config ${name}.${part}`)
  }
  for (const change of Array.isArray(config.postgres_changes) ? config.postgres_changes : []) {
    asked.add(`changes event ${change?.event}`)
    for (const [, not, operator] of String(change?.filter ?? '').matchAll(/=(not\.)?([a-z]+)\./g)) { if (not) asked.add('changes filter not'); asked.add(`changes filter ${operator}`) }
  }
}

/** A statement asked of the database : the functions and tables of Realtime, and the settings of the Data API it names. */
export function statement(sql) { for (const [name] of sql.matchAll(/(realtime|pgrst)\.\w+/g)) asked.add(`sql ${name}`) }
/** A command of the command line : its words. */
export function command(words) { asked.add(`command ${words.filter((word) => /^[a-z][a-z-]*$/.test(word)).slice(0, 5).join(' ')}`) }

/** From now on what a story asks is noted. */
export function watch() {
  const { fetch, WebSocket } = globalThis
  globalThis.fetch = (address, options = {}) => { request(options.method ?? address?.method ?? 'GET', address?.url ?? String(address), options.headers ?? address?.headers); return fetch(address, options) }
  for (const way of ['request', 'get']) {
    const asks = http[way]
    http[way] = (first, second, ...rest) => {
      const isAddress = typeof first === 'string' || first instanceof URL, { method = 'GET', path, headers } = { ...(isAddress ? {} : first), ...(typeof second === 'object' ? second : {}) }
      if (isAddress || path) request(method, isAddress ? String(first) : path, headers)
      return asks(first, second, ...rest)
    }
  }
  syncBuiltinESMExports()
  globalThis.WebSocket = class extends WebSocket {
    constructor(address, ...rest) { super(address, ...rest); request('GET', String(address).replace(/^ws/, 'http')) }
    send(data) { if (this.url.includes('/realtime/v1')) message(data); return super.send(data) }
  }
}
