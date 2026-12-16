// Tokens of the company directory (scripts/issuer.mjs), signed with its key as its own sign-in would sign them : the
// tokens of another sign-in service, which [auth.third_party.custom.directory] of config.jsonc lets in.
import { createPrivateKey, generateKeyPairSync, sign, type KeyObject } from 'node:crypto'
import { existsSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { ROOT } from './env'
import { settings } from './settings'

const KEY = path.join(ROOT, '.issuer', 'key.json')

/** The issuer of the directory, as the settings name it. */
export const directoryIssuer = (settings.auth.third_party?.custom?.directory?.issuer_url ?? '').replace(/\/+$/, '')

function keyOfTheDirectory(): { kid: string; key: KeyObject } {
    if (!existsSync(KEY)) throw new Error('The directory has no key : npm run issuer:start (npm run supabase:start starts it too).')
    const { kid, jwk } = JSON.parse(readFileSync(KEY, 'utf8'))
    return { kid, key: createPrivateKey({ key: jwk, format: 'jwk' }) }
}

const part = (value: unknown) => Buffer.from(JSON.stringify(value)).toString('base64url')

/** A token with this header and these claims, signed with the directory's key (RS256). */
export function signAsDirectory(header: Record<string, unknown>, claims: Record<string, unknown>): string {
    const { key } = keyOfTheDirectory()
    const input = `${part(header)}.${part(claims)}`
    return `${input}.${sign('RSA-SHA256', Buffer.from(input), key).toString('base64url')}`
}

/** The key id the directory publishes. */
export const directoryKid = (): string => keyOfTheDirectory().kid

/**
 * A token of the directory for one of its people : `role` authenticated, as Supabase's docs ask of another service.
 * `forged` : signed by a key the directory does not publish, with the directory's key id.
 */
export function directoryToken(sub: string, { forged = false } = {}): string {
    const { kid, key } = keyOfTheDirectory()
    const now = Math.floor(Date.now() / 1000)
    const claims = { iss: directoryIssuer, sub, role: 'authenticated', email: `${sub.split('|').pop()}@directory.example`, iat: now, exp: now + 3600 }
    const input = `${part({ alg: 'RS256', typ: 'JWT', kid })}.${part(claims)}`
    const signer = forged ? generateKeyPairSync('rsa', { modulusLength: 2048 }).privateKey : key
    return `${input}.${sign('RSA-SHA256', Buffer.from(input), signer).toString('base64url')}`
}
