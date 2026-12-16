#!/usr/bin/env node
// Runs the suite against a target, and records the golden answers on Supabase.
//   node scripts/run-tests.mjs [--target=supabase|api-maker] [--record] [group …]
// A group is the name of a test file : settings, rest, rpc, graphql, queues, auth, rls, storage, realtime, functions,
// types, tokens, cron (SLOW=1).
import { spawnSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const args = process.argv.slice(2)
const named = args.find((arg) => arg.startsWith('--target='))
const record = args.includes('--record')
const groups = args.filter((arg) => !arg.startsWith('--'))

const envFile = path.join(ROOT, '.env.test.local')
const written = existsSync(envFile) ? /^TARGET=(.*)$/m.exec(readFileSync(envFile, 'utf8'))?.[1]?.trim() : undefined
const target = named ? named.slice('--target='.length) : (written ?? 'supabase')

if (target !== 'supabase' && target !== 'api-maker') {
    console.error(`Unknown target ${target} : supabase or api-maker.`)
    process.exit(2)
}
if (record && target !== 'supabase') {
    console.error('Golden answers are recorded on Supabase only.')
    process.exit(2)
}
if (written !== target) {
    console.error(`.env.test.local is ${written ? `for ${written}` : 'missing'} : run npm run env:${target} first.`)
    process.exit(2)
}

const vitest = path.join(path.dirname(createRequire(import.meta.url).resolve('vitest/package.json')), 'vitest.mjs')
const run = spawnSync(process.execPath, [vitest, 'run', ...groups], {
    cwd: ROOT,
    stdio: 'inherit',
    env: { ...process.env, TARGET: target, RECORD: record ? '1' : '0' },
})
process.exit(run.status ?? 1)
