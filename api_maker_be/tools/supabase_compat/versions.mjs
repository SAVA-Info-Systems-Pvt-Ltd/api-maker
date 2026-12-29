// The versions of Supabase the comparison is made with : versions.json, or the file AM_COMPAT_VERSIONS names (watch.mjs writes one for the
// newest ones).
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

export const FILE = process.env.AM_COMPAT_VERSIONS ?? fileURLToPath(new URL('versions.json', import.meta.url))
export const versions = JSON.parse(readFileSync(FILE, 'utf8'))
