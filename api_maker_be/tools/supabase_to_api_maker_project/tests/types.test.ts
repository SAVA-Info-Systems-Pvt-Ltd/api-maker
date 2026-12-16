// Group types : the TypeScript types of the database, as `supabase gen types typescript` writes them.
// On Supabase : `npm run gen:types` writes src/database.types.ts, and RECORD=1 keeps a copy as the golden one.
// On API Maker : TYPES_FILE=<file written by `api-maker supabase gen types typescript`> npm run test:api-maker -- types
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { expect, it } from 'vitest'
import { ROOT, env } from './support/env'

const GOLDEN = path.join(ROOT, 'tests', 'golden', 'types', 'database.types.ts')

it('generated types equal the recorded ones', () => {
    const file = process.env.TYPES_FILE ?? path.join(ROOT, 'src', 'database.types.ts')
    const text = readFileSync(file, 'utf8')
    if (env.record) {
        mkdirSync(path.dirname(GOLDEN), { recursive: true })
        writeFileSync(GOLDEN, text)
        return
    }
    if (!existsSync(GOLDEN)) throw new Error('No recorded types : record them on Supabase first (npm run test:record).')
    expect(text).toBe(readFileSync(GOLDEN, 'utf8'))
})
