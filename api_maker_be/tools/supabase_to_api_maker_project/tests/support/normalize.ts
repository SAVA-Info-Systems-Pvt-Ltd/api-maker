// Answers hold values that change at every run : ids made by the database, times, tokens.
// normalize() puts stable marks in their place, so an answer recorded on Supabase compares with API Maker's.
//
// - UUIDs : the known ones by name (<alice>, <team:rocket>), the others numbered in the order they appear (<uuid:1>).
// - Times (ISO 8601 or PostgreSQL text) : <time>. Dates without a time stay : they are data.
// - JWTs : <jwt>. The token of a signed URL : token=<token>. The API's own address : <api>.
// - Keys whose values are random by nature (refresh_token, etag, presence_ref…) : <volatile>.
// - The ways a person signed in (`amr`) by their names : they come newest first, and two of the same second in any order.
// - Object keys are sorted. Numbers (ids made by identity columns) stay : the suite resets them before each file.
import { env } from './env'

const UUID = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/gi
const TIME = /\b\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}(?::?\d{2})?)?/g
const JWT = /\beyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]*/g
const URL_TOKEN = /([?&](?:token|t)=)[^&#"\s]+/g

const VOLATILE = new Set([
    'access_token',
    'refresh_token',
    'provider_token',
    'provider_refresh_token',
    'token',
    'token_hash',
    'hashed_token',
    'email_otp',
    'nonce',
    'etag',
    'eTag',
    'e_tag',
    'version',
    'expires_at',
    'expires_in_ms',
    'iat',
    'exp',
    'auth_time',
    'timestamp',
    'messageId',
    'message_id',
    'session_id',
    'presence_ref',
    'phx_ref',
    'phx_ref_prev',
    'ref',
    'join_ref',
    'secret',
    'qr_code',
    'uri',
    'x-request-id',
    'sb-request-id',
])

export function normalize(value: unknown, known: ReadonlyMap<string, string> = new Map()): unknown {
    const names = new Map<string, string>()
    for (const [id, name] of known) names.set(id.toLowerCase(), name)
    let next = 1
    const markOf = (uuid: string): string => {
        const key = uuid.toLowerCase()
        let mark = names.get(key)
        if (!mark) {
            mark = `<uuid:${next++}>`
            names.set(key, mark)
        }
        return mark
    }
    const text = (s: string): string =>
        s
            .split(env.apiUrl)
            .join('<api>')
            .replace(JWT, '<jwt>')
            .replace(URL_TOKEN, '$1<token>')
            .replace(UUID, markOf)
            .replace(TIME, '<time>')

    const walk = (v: unknown, key?: string): unknown => {
        if (key !== undefined && VOLATILE.has(key)) return v === null || v === undefined ? v : '<volatile>'
        if (typeof v === 'string') return text(v)
        if (Array.isArray(v)) {
            const method = (item: unknown): string => String((item as { method?: unknown } | null)?.method ?? '')
            const items = key === 'amr' ? [...v].sort((a, b) => (method(a) < method(b) ? -1 : 1)) : v
            return items.map((item) => walk(item))
        }
        if (v instanceof Uint8Array) return `<${v.byteLength} bytes>`
        if (v && typeof v === 'object') {
            const out: Record<string, unknown> = {}
            for (const k of Object.keys(v).sort()) out[k] = walk((v as Record<string, unknown>)[k], k)
            return out
        }
        return v
    }
    return walk(value)
}
