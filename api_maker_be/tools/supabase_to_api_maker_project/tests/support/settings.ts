// supabase/config.jsonc as the suite reads it : JSON with comments, as the Supabase CLI reads it (TypeScript reads its own
// tsconfig.json the same way), and the files beside it which the settings name.
import { createHash } from 'node:crypto'
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs'
import path from 'node:path'
import ts from 'typescript'
import { ROOT, readEnvFile } from './env'

/** A bucket of `storage.buckets`. */
export interface BucketSettings {
    public?: boolean
    file_size_limit?: string
    allowed_mime_types?: string[]
    objects_path?: string
    objects_metadata_path?: string
}

/** The parts of the file the suite reads. */
export interface Settings {
    api: { schemas: string[]; max_rows: number }
    db: {
        vault?: Record<string, string>
        seed?: { enabled?: boolean; sql_paths?: string[] }
    }
    storage: { file_size_limit?: string; buckets?: Record<string, BucketSettings> }
    auth: {
        site_url: string
        additional_redirect_urls: string[]
        jwt_expiry: number
        enable_signup: boolean
        enable_anonymous_sign_ins: boolean
        minimum_password_length: number
        email: { enabled: boolean; enable_confirmations: boolean }
        sms: { enabled: boolean; enable_confirmations: boolean }
        external: Record<string, { enabled: boolean }>
        third_party?: { custom?: Record<string, { enabled: boolean; issuer_url: string }> }
    }
}

const file = path.join(ROOT, 'supabase', 'config.jsonc')
const read = ts.parseConfigFileTextToJson(file, readFileSync(file, 'utf8'))

/** Why supabase/config.jsonc could not be read, when it could not. */
export const settingsError = read.error
export const settings: Settings = read.config

/** A folder of supabase/ which the settings name (`./brand`). */
export const inSupabase = (written: string): string => path.join(ROOT, 'supabase', written)

/** The SHA-256 of some bytes, in hexadecimal. */
export const sha256 = (bytes: string | Buffer): string => createHash('sha256').update(bytes).digest('hex')

/**
 * A value of the settings, as the CLI reads it : `env(NAME)` is the variable of the environment, else of supabase/.env.
 * Undefined when that variable is not set.
 */
export function valueOf(written: string): string | undefined {
    const asked = /^env\((\w+)\)$/.exec(written.trim())
    if (!asked) return written
    return process.env[asked[1]] || readEnvFile(inSupabase('.env'))[asked[1]] || undefined
}

/** A size of the settings in bytes : `50MiB`, `1MB`, `512KiB`, `100`. */
export function bytesOf(size: string): number {
    const asked = /^(\d+(?:\.\d+)?)\s*([KMGT]?)(i?)B?$/i.exec(size.trim())
    if (!asked) throw new Error(`Not a size : ${size}`)
    const power = ' KMGT'.indexOf(asked[2].toUpperCase() || ' ')
    return Math.round(Number(asked[1]) * (asked[3] ? 1024 : 1000) ** power)
}

/** What the CLI does not upload from a folder of a bucket. */
const NOT_UPLOADED = new Set(['.DS_Store', 'Thumbs.db', 'desktop.ini'])

/** The files below a folder, `/`-separated and sorted : what `objects_path` uploads. */
export function filesBelow(folder: string, prefix = ''): string[] {
    const found: string[] = []
    for (const name of readdirSync(folder).sort()) {
        if (NOT_UPLOADED.has(name)) continue
        const full = path.join(folder, name)
        if (statSync(full).isDirectory()) found.push(...filesBelow(full, `${prefix}${name}/`))
        else found.push(`${prefix}${name}`)
    }
    return found.sort()
}

/** A name of a pattern as a regular expression : `*`, `?` and `[…]` within one name. */
function patternOf(name: string): RegExp {
    const source = name.replace(/[.+^${}()|\\]/g, '\\$&').replaceAll('*', '[^/]*').replaceAll('?', '[^/]')
    return new RegExp(`^${source}$`)
}

/**
 * The files of `[db.seed] sql_paths`, as the CLI names them (`supabase/seeds/10_plans.sql`) : each path under supabase/,
 * a file or a pattern, the files of a pattern in the order of their names, each file once.
 */
export function seedFiles(paths: string[]): string[] {
    const files: string[] = []
    for (const written of paths) {
        const parts = path.posix.normalize(`supabase/${written}`).split('/')
        let found = ['']
        for (const part of parts) {
            const next: string[] = []
            for (const at of found) {
                if (!/[*?[]/.test(part)) {
                    if (existsSync(path.join(ROOT, at, part))) next.push(path.posix.join(at, part))
                    continue
                }
                const folder = path.join(ROOT, at)
                if (!existsSync(folder) || !statSync(folder).isDirectory()) continue
                for (const name of readdirSync(folder).sort()) if (patternOf(part).test(name)) next.push(path.posix.join(at, name))
            }
            found = next
        }
        for (const name of found.sort()) if (!files.includes(name)) files.push(name)
    }
    return files
}
