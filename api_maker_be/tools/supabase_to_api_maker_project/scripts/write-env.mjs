#!/usr/bin/env node
// Writes .env.test.local, which the suite reads : the URLs and keys of the target, taken from its own status command.
//   node scripts/write-env.mjs supabase     ->  supabase status -o env
//   node scripts/write-env.mjs api-maker    ->  api-maker supabase status -o env   (it prints the same names ;
//                                               AM_ENGINE_PATH=<api_maker_be> runs that program instead of npx)
//   node scripts/write-env.mjs files        ->  only the two files below (npm run supabase:start runs it first)
// Also makes, from their examples, the files of a local run which are missing : supabase/.env (the values of the env(…)
// of config.jsonc : the secrets of [db.vault], written when the database is made) and supabase/functions/.env (the
// secrets of the functions).
import { spawnSync } from 'node:child_process'
import { copyFileSync, existsSync, readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const target = process.argv[2]
if (target !== 'supabase' && target !== 'api-maker' && target !== 'files') {
    console.error('Usage : node scripts/write-env.mjs supabase|api-maker|files')
    process.exit(2)
}

const settingsEnv = path.join(ROOT, 'supabase', '.env')
const functionsEnv = path.join(ROOT, 'supabase', 'functions', '.env')
for (const [file, read] of [
    [settingsEnv, 'the database is made again (npm run db:reset), so Vault gets its secrets'],
    [functionsEnv, 'the stack starts again, so the functions read it'],
]) {
    if (existsSync(file)) continue
    copyFileSync(`${file}.example`, file)
    console.log(`Made ${path.relative(ROOT, file)} from its example : it is read when ${read}.`)
}
if (target === 'files') process.exit(0)

const command = target === 'supabase' ? ['supabase', 'status', '-o', 'env'] : ['api-maker', 'supabase', 'status', '-o', 'env']
// AM_ENGINE_PATH : an api_maker_be program (a build of API Maker's sources) instead of `npx api-maker`.
const engine = target === 'api-maker' ? process.env.AM_ENGINE_PATH : undefined
const run = engine
    ? spawnSync(engine, ['project', 'supabase', 'status', '-o', 'env', `--dir=${path.join(ROOT, 'api_maker')}`], { cwd: ROOT, encoding: 'utf8' })
    : spawnSync('npx', ['--no-install', ...command], {
          cwd: ROOT,
          encoding: 'utf8',
          shell: process.platform === 'win32',
      })
if (run.status !== 0) {
    console.error(run.stderr || run.stdout)
    console.error(`\`${command.join(' ')}\` failed : is the ${target} stack running ?`)
    process.exit(1)
}

/** KEY="value" lines, as both status commands print them. */
function parse(text) {
    const values = {}
    for (const line of text.split(/\r?\n/)) {
        const match = /^\s*([A-Z0-9_]+)=(.*?)\s*$/.exec(line)
        if (match) values[match[1]] = match[2].replace(/^"(.*)"$/, '$1')
    }
    return values
}

const status = parse(run.stdout)
const pick = (...names) => names.map((name) => status[name]).find(Boolean) ?? ''
const secrets = parse(readFileSync(functionsEnv, 'utf8'))

const values = {
    TARGET: target,
    API_URL: pick('API_URL'),
    PUBLISHABLE_KEY: pick('PUBLISHABLE_KEY'),
    SECRET_KEY: pick('SECRET_KEY'),
    ANON_KEY: pick('ANON_KEY'),
    SERVICE_ROLE_KEY: pick('SERVICE_ROLE_KEY'),
    JWT_SECRET: pick('JWT_SECRET'),
    DB_URL: pick('DB_URL'),
    MAIL_URL: pick('MAILPIT_URL', 'INBUCKET_URL'),
    SIGNING_SECRET: secrets.SIGNING_SECRET ?? '',
}

const missing = []
if (!values.API_URL) missing.push('API_URL')
if (!values.MAIL_URL) missing.push('MAILPIT_URL')
if (!values.PUBLISHABLE_KEY && !values.ANON_KEY) missing.push('PUBLISHABLE_KEY or ANON_KEY')
if (!values.SECRET_KEY && !values.SERVICE_ROLE_KEY) missing.push('SECRET_KEY or SERVICE_ROLE_KEY')
if (missing.length > 0) {
    console.error(`The status of ${target} has no ${missing.join(', ')} :\n${run.stdout}`)
    process.exit(1)
}

const text = `${Object.entries(values)
    .map(([name, value]) => `${name}=${value}`)
    .join('\n')}\n`
writeFileSync(path.join(ROOT, '.env.test.local'), text, { mode: 0o600 })
console.log(`Wrote .env.test.local for ${target} (${values.API_URL}).`)
