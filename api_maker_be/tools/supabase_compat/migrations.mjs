#!/usr/bin/env node
// The steps Supabase's services take to bring their schemas up to date (`auth`, `storage`, `realtime`), written for the engine, which
// takes them in a database no service of Supabase serves any more (crates/am-core/src/supabase/service_schemas.rs). To be run when
// versions.json names new versions :
//
//   ./supabase.sh up && node migrations.mjs
//
// The three services are started once on a fresh database whose log keeps every statement. What each one says between two notes of
// its own history is a step.
import { execFileSync } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import { setTimeout as pause } from 'node:timers/promises'
import { versions } from './versions.mjs'

const NET = 'am-compat-steps', OUT = new URL('../../crates/am-core/src/supabase/machine/service_steps.sql', import.meta.url)
const docker = (...words) => execFileSync('docker', words, { encoding: 'utf8', maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'inherit'] })
const quiet = (...words) => { try { return execFileSync('docker', words, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }) } catch { return '' } }
const clean = () => { quiet('rm', '-f', '-v', ...['db', 'auth', 'storage', 'realtime'].map((name) => `${NET}-${name}`)); quiet('network', 'rm', NET) }
const psql = (sql) => execFileSync('docker', ['exec', '-i', `${NET}-db`, 'psql', '-h', '127.0.0.1', '-U', 'supabase_admin', '-d', 'postgres', '-qtA', '-v', 'ON_ERROR_STOP=1'], { input: sql, encoding: 'utf8', stdio: ['pipe', 'pipe', 'pipe'] }).trim()

/** Every statement of the three services, in their order, with their parameters. */
async function recorded() {
  clean(); docker('network', 'create', NET)
  const of = (name, what) => docker('inspect', `supabase_${name}_am-compat`, '--format', what).trim()
  docker('run', '-d', '--name', `${NET}-db`, '--network', NET, '--network-alias', 'db', '-e', 'POSTGRES_PASSWORD=postgres', of('db', '{{.Config.Image}}'), 'postgres', '-c', 'config_file=/etc/postgresql/postgresql.conf',
    ...['logging_collector=on', 'log_destination=jsonlog', 'log_directory=/tmp/pglog', 'log_filename=all.log', 'log_statement=all', 'log_rotation_size=0', 'log_rotation_age=0'].flatMap((setting) => ['-c', setting]))
  // (The image starts it twice : the second time it listens for others.)
  for (let time = 0; ; time++) { try { if (psql('select count(*) from auth.schema_migrations') > 0) break } catch { /* not yet */ } if (time > 90) throw new Error('the database did not start'); await pause(1000) }
  psql(['auth_admin', 'storage_admin', 'admin'].map((name) => `alter role supabase_${name} set log_statement = 'all'; alter role supabase_${name} with password 'postgres';`).join('\n') +
    // (A first note, or Realtime makes everything at once from a dump of its own.)
    `create schema if not exists _realtime; create schema if not exists realtime; create table realtime.schema_migrations (version bigint primary key, inserted_at timestamp(0) default now()); insert into realtime.schema_migrations values (1);`)
  for (const [name, words] of [['auth', ['auth']], ['storage', []], ['realtime', []]]) {
    const env = of(name, '{{range .Config.Env}}{{println .}}{{end}}').split('\n').filter((line) => line && !line.startsWith('PATH=')).map((line) => line.replaceAll('supabase_db_am-compat', 'db'))
    docker('run', '-d', '--name', `${NET}-${name}`, '--network', NET, ...env.flatMap((line) => ['-e', line]), of(name, '{{.Config.Image}}'), ...words)
  }
  const done = () => psql(`select (select count(*) from auth.schema_migrations) || ' ' || (select count(*) from realtime.schema_migrations) || ' ' || coalesce((select count(*) from storage.migrations), 0)`)
  for (let last, same = 0; same < 5; ) { await pause(2000); let now; try { now = done() } catch { continue } if (now === last) same++; else same = 0; last = now }
  const log = docker('exec', `${NET}-db`, 'cat', '/tmp/pglog/all.json')
  clean()
  return log.split('\n').filter((line) => line.startsWith('{')).map((line) => JSON.parse(line)).map(({ user, application_name, message, detail }) => {
    const [, sql] = message.match(/^(?:statement|execute [^:]*): ([\s\S]*)$/) ?? []
    return { user, app: application_name, sql: sql?.trim(), values: [...(detail ?? '').matchAll(/\$\d+ = (?:'((?:[^']|'')*)'|NULL)/g)].map(([, value]) => value) }
  }).filter(({ sql }) => sql)
}

/** What a service says for itself : no part of a step. */
const OWN = /^(begin|commit|start transaction|rollback|lock table|select 1$|show |set (statement_timeout|multigres|search_path)|select pg_(try_)?advisory|select exists|select s0\.|select \* from schema_migrations|select id, name, hash|create table if not exists "realtime"\."schema_migrations"|select count\(\*\)::int from realtime\.schema_migrations)/i
/** A step runs in one transaction here : an index is made in it, and it does not commit by itself. */
const inOne = (sql) => sql.replace(/\b(index)\s+concurrently\b/gi, '$1').replace(/^\s*COMMIT;\s*$/gm, '')
const NOTES = {
  auth: { mine: ({ app }) => app === 'auth_migrations', noted: ({ sql }) => sql.match(/^insert into schema_migrations \(version\) values \('(\d+)'\)/i)?.slice(1) },
  storage: { mine: ({ user }) => user === 'supabase_storage_admin', noted: ({ sql, values }) => /^INSERT INTO migrations \("id"/.test(sql) && values },
  realtime: { mine: ({ app }) => app === 'realtime_migrations', noted: ({ sql, values }) => /^INSERT INTO "realtime"\."schema_migrations"/.test(sql) && values.slice(0, 1) },
}

const log = await recorded(), { services } = versions
let text = `-- The steps of Supabase's services on their own schemas, taken by migrations.mjs of tools/supabase_compat from the statements of
-- Supabase Auth ${services.gotrue} (MIT license), Storage ${services.storage} and Realtime ${services.realtime} (Apache 2.0 license). Not written by hand.
`
const counts = {}
for (const [service, { mine, noted }] of Object.entries(NOTES)) {
  let step = [], made = false
  // What Storage says of itself before its first step, and every step may ask : told to each one again, for its transaction alone.
  const about = log.filter(mine).find(({ sql }) => /^SELECT\s+set_config\('storage\./.test(sql))?.sql
  if (about) text += `-- >>> ${service} about\n${about.replace(/;\s*$/, '').replaceAll(', false)', ', true)')};\n`
  for (const said of log.filter(mine)) {
    const note = noted(said)
    if (said.sql === about) continue
    if (note) {
      text += `--\u0020>>> ${service} ${note.join(' ')}\n${step.length ? `${step.join(';\n')};\n` : ''}`
      counts[service] = (counts[service] ?? 0) + 1; step = []; made = false
    } else if (/^-- storage-migrations generate-sql/.test(said.sql)) {
      // It asks the server for the statement which fits it, and runs that : both at once.
      step.push(`DO $made$ DECLARE made text; BEGIN ${inOne(said.sql).replace(/;\s*$/, '').replace(/^SELECT/m, 'SELECT (').replace(/ AS sql$/, ') INTO made')}; EXECUTE made; END $made$`); made = true
    // (A step is a text without parameters : what has some is a question of the service itself.)
    } else if (!made && !said.values.length && !OWN.test(said.sql.replace(/^(\s*--.*\n)+/, ''))) step.push(inOne(said.sql).replace(/;\s*$/, ''))
  }
}
writeFileSync(OUT, text)
console.log(counts, `${(text.length / 1024).toFixed(0)} KB`)
