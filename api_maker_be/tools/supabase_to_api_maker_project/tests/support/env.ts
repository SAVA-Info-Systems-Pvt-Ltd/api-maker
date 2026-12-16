// What the suite runs against : read from the environment, then from .env.test.local (npm run env:supabase or
// npm run env:api-maker writes it from the target's own status command).
import { existsSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..')

export function readEnvFile(file: string): Record<string, string> {
    if (!existsSync(file)) return {}
    const values: Record<string, string> = {}
    for (const line of readFileSync(file, 'utf8').split(/\r?\n/)) {
        const match = /^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.*?)\s*$/.exec(line)
        if (!match) continue
        let value = match[2]
        const quoted = (value.startsWith('"') && value.endsWith('"')) || (value.startsWith("'") && value.endsWith("'"))
        if (quoted && value.length >= 2) value = value.slice(1, -1)
        values[match[1]] = value
    }
    return values
}

const fromFile = readEnvFile(path.join(ROOT, '.env.test.local'))
const valueOf = (name: string): string | undefined => process.env[name] || fromFile[name] || undefined

function required(...names: string[]): string {
    for (const name of names) {
        const value = valueOf(name)
        if (value) return value
    }
    throw new Error(`${names.join(' or ')} is not set : run npm run env:supabase (or npm run env:api-maker) first`)
}

export type Target = 'supabase' | 'api-maker'

export const env = {
    /** Where the suite runs : Supabase (where the golden answers are recorded) or API Maker. */
    target: (valueOf('TARGET') ?? 'supabase') as Target,
    /** RECORD=1 writes the golden answers instead of comparing with them (on Supabase only). */
    record: valueOf('RECORD') === '1',
    /** SLOW=1 runs the tests that wait a minute (pg_cron). */
    slow: valueOf('SLOW') === '1',
    apiUrl: required('API_URL').replace(/\/+$/, ''),
    /** The key a browser holds : the publishable key, else the legacy anon JWT. */
    publicKey: required('PUBLISHABLE_KEY', 'ANON_KEY'),
    /** The key a server holds : the secret key, else the legacy service_role JWT. */
    secretKey: required('SECRET_KEY', 'SERVICE_ROLE_KEY'),
    /** The legacy anon JWT key, when the target still has one. */
    legacyAnonKey: valueOf('ANON_KEY'),
    /** The web API of the mail catcher (Mailpit). */
    mailUrl: required('MAIL_URL').replace(/\/+$/, ''),
    signingSecret: valueOf('SIGNING_SECRET') ?? 'sample-signing-secret-not-real',
    /** The JWT secret of the target : what its legacy keys and its HS256 tokens are signed with. */
    jwtSecret: valueOf('JWT_SECRET') ?? '',
}

export const functionsUrl = `${env.apiUrl}/functions/v1`
