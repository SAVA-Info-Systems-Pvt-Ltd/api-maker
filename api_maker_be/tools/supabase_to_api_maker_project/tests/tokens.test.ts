// Group tokens : what each service answers to a token it refuses, and to some it takes. PostgREST (/rest/v1), Auth
// (/auth/v1/user), Storage (a bucket) and the Edge Runtime (a function with verify_jwt) each read a token in their own
// order and refuse it in their own words : those words are recorded on Supabase, then compared on API Maker.
//
// Left out on purpose : a token which names another `iss` but is signed by the key of the directory
// ([auth.third_party.custom.directory]). Supabase's PostgREST, Storage and Edge Runtime check no `iss` and take it ; API
// Maker refuses it, a key of an issuer signing the tokens of that issuer alone.
import { createHmac, generateKeyPairSync, sign, type KeyObject } from 'node:crypto'
import { beforeAll, describe, it } from 'vitest'
import { env } from './support/env'
import { golden } from './support/golden'
import { directoryIssuer, directoryKid, signAsDirectory } from './support/issuer'
import { http } from './support/shapes'

const now = Math.floor(Date.now() / 1000)
const b64 = (value: unknown) => Buffer.from(typeof value === 'string' ? value : JSON.stringify(value)).toString('base64url')

type Claims = Record<string, unknown>

/** The claims of a user of the project, with some changed (`undefined` takes one away). */
const claims = (more: Claims = {}): Claims => {
    const all: Claims = { sub: '00000000-0000-4000-8000-000000000001', role: 'authenticated', aud: 'authenticated', iat: now, exp: now + 3600, ...more }
    return Object.fromEntries(Object.entries(all).filter(([, value]) => value !== undefined))
}

const hmac = (header: unknown, payload: unknown, secret = env.jwtSecret, bits = 256) => {
    const input = `${b64(header)}.${b64(payload)}`
    return `${input}.${createHmac(`sha${bits}`, secret).update(input).digest('base64url')}`
}
const hs256 = (more: Claims = {}) => hmac({ alg: 'HS256', typ: 'JWT' }, claims(more))

const signed = (algorithm: 'RSA-SHA256' | 'SHA256', header: unknown, payload: unknown, key: KeyObject) => {
    const input = `${b64(header)}.${b64(payload)}`
    const options = algorithm === 'SHA256' ? { key, dsaEncoding: 'ieee-p1363' as const } : key
    return `${input}.${sign(algorithm, Buffer.from(input), options).toString('base64url')}`
}

/** Keys nobody published. */
const strangers = {
    rsa: generateKeyPairSync('rsa', { modulusLength: 2048 }).privateKey,
    ec: generateKeyPairSync('ec', { namedCurve: 'P-256' }).privateKey,
}

/** The key id of the project's own key of ES256, as it publishes it. */
let projectKid = 'none'

beforeAll(async () => {
    const published = (await (await fetch(`${env.apiUrl}/auth/v1/.well-known/jwks.json`)).json()) as { keys?: { kty: string; kid: string }[] }
    projectKid = published.keys?.find((key) => key.kty === 'EC')?.kid ?? 'none'
})

/** What the four services answer to one token. */
async function answers(token: string) {
    const ask = async (path: string) =>
        http(await fetch(`${env.apiUrl}${path}`, { headers: { apikey: env.publicKey, authorization: `Bearer ${token}` } }))
    return {
        rest: await ask('/rest/v1/plans?select=id&limit=1'),
        auth: await ask('/auth/v1/user'),
        storage: await ask('/storage/v1/bucket/brand'),
        function: await ask('/functions/v1/task-digest'),
    }
}

const directory = (more: Claims = {}) =>
    signAsDirectory({ alg: 'RS256', typ: 'JWT', kid: directoryKid() }, { iss: directoryIssuer, sub: 'directory|ada', role: 'authenticated', iat: now, exp: now + 3600, ...more })

/** The tokens, by name : each one is made when its test runs (the key id of the project is read first). */
const tokens: Record<string, () => string> = {
    'one part': () => 'abc',
    'two parts': () => 'abc.def',
    'four parts': () => `${hs256()}.more`,
    'three parts of garbage': () => 'abc.def.ghi',
    'a header which is no JSON': () => `${b64('not json')}.${b64(claims())}.${b64('sig')}`,
    'a header with a comma after its last value': () => `${b64('{"alg":"HS256",}')}.${b64(claims())}.${b64('sig')}`,
    'a header which is a JSON array': () => `${b64([1, 2])}.${b64(claims())}.${b64('sig')}`,
    'a header with a character which is no Base64': () => `ey*J.${b64(claims())}.${b64('sig')}`,
    'a signature with a character which is no Base64': () => hs256().replace(/\.[^.]+$/, '.ab*cd'),
    'no alg': () => hmac({ typ: 'JWT' }, claims()),
    'alg XYZ': () => hmac({ alg: 'XYZ', typ: 'JWT' }, claims()),
    'alg none': () => `${b64({ alg: 'none', typ: 'JWT' })}.${b64(claims())}.`,
    'HS256 signed with another secret': () => hmac({ alg: 'HS256', typ: 'JWT' }, claims(), 'another-secret-another-secret-another-secret'),
    'HS256 with a key id nobody has': () => hmac({ alg: 'HS256', typ: 'JWT', kid: 'nobody' }, claims()),
    'HS512 signed with the secret': () => hmac({ alg: 'HS512', typ: 'JWT' }, claims(), env.jwtSecret, 512),
    'ES256 with the key id of the project, another key': () => signed('SHA256', { alg: 'ES256', typ: 'JWT', kid: projectKid }, claims(), strangers.ec),
    'ES256 with a key id nobody has': () => signed('SHA256', { alg: 'ES256', typ: 'JWT', kid: 'nobody' }, claims(), strangers.ec),
    'ES256 without a key id, another key': () => signed('SHA256', { alg: 'ES256', typ: 'JWT' }, claims(), strangers.ec),
    'RS256 without a key id, another key': () => signed('RSA-SHA256', { alg: 'RS256', typ: 'JWT' }, claims(), strangers.rsa),
    'RS256 with a key id nobody has': () => signed('RSA-SHA256', { alg: 'RS256', typ: 'JWT', kid: 'nobody' }, claims(), strangers.rsa),
    'RS256 with a key id which is a number': () => signed('RSA-SHA256', { alg: 'RS256', typ: 'JWT', kid: 5 }, claims(), strangers.rsa),
    'RS256 with the key id of the project': () => signed('RSA-SHA256', { alg: 'RS256', typ: 'JWT', kid: projectKid }, claims(), strangers.rsa),
    'RS256 with the key id of the directory, another key': () =>
        signed('RSA-SHA256', { alg: 'RS256', typ: 'JWT', kid: directoryKid() }, { iss: directoryIssuer, sub: 'x', role: 'authenticated', exp: now + 3600 }, strangers.rsa),
    'the directory : a person': () => directory(),
    'the directory : expired': () => directory({ iat: now - 7200, exp: now - 3600 }),
    'HS256 expired an hour ago': () => hs256({ iat: now - 7200, exp: now - 3600 }),
    'HS256 expired 10 seconds ago': () => hs256({ iat: now - 3600, exp: Math.floor(Date.now() / 1000) - 10 }),
    'HS256 expired 40 seconds ago': () => hs256({ iat: now - 3600, exp: Math.floor(Date.now() / 1000) - 40 }),
    'HS256 not before an hour from now': () => hs256({ nbf: now + 3600 }),
    'HS256 issued an hour from now': () => hs256({ iat: now + 3600 }),
    'HS256 whose exp is a text': () => hs256({ exp: 'soon' }),
    'HS256 without exp': () => hs256({ exp: undefined }),
    'HS256 whose claims are no JSON': () => hmac({ alg: 'HS256', typ: 'JWT' }, 'not json'),
    'HS256 whose claims are a JSON array': () => hmac({ alg: 'HS256', typ: 'JWT' }, [1, 2]),
    'HS256 of the project': () => hs256(),
}

describe('a token in Authorization', () => {
    for (const [name, token] of Object.entries(tokens)) {
        it(name, async () => {
            golden(name, await answers(token()))
        })
    }
})
