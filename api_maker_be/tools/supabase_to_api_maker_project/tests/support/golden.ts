// The golden answers : recorded on Supabase (RECORD=1), compared with on every other run.
// One file per case : tests/golden/<test file>/<case>.json.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { expect } from 'vitest'
import { ROOT, env } from './env'
import { normalize } from './normalize'

const GOLDEN = path.join(ROOT, 'tests', 'golden')

let known: ReadonlyMap<string, string> = new Map()

/** The ids the answers name (users, teams) and the marks that stand for them. */
export function useNames(names: ReadonlyMap<string, string>): void {
    known = names
}

function groupOfThisTest(): string {
    const file = expect.getState().testPath ?? 'unknown'
    return path.basename(file).replace(/\.test\.[cm]?[jt]s$/, '')
}

function fileNameOf(name: string): string {
    return name
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, '-')
        .replace(/^-+|-+$/g, '')
}

/** Records the answer, or checks it against the one recorded on Supabase. */
export function golden(name: string, value: unknown): void {
    const normalized = JSON.parse(JSON.stringify(normalize(value, known)) ?? 'null')
    const file = path.join(GOLDEN, groupOfThisTest(), `${fileNameOf(name)}.json`)
    if (env.record) {
        if (env.target !== 'supabase') throw new Error('Golden answers are recorded on Supabase only.')
        mkdirSync(path.dirname(file), { recursive: true })
        writeFileSync(file, `${JSON.stringify(normalized, null, 2)}\n`)
        return
    }
    if (!existsSync(file)) {
        throw new Error(`No golden answer ${path.relative(ROOT, file)} : record it on Supabase first (npm run test:record).`)
    }
    expect(normalized, name).toEqual(JSON.parse(readFileSync(file, 'utf8')))
}
