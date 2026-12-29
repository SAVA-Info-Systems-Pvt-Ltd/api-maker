#!/usr/bin/env node
// The data of the unit tests of `gen types` (crates/am-supabase/tests/data), made anew : the catalog and the rest a database says to the
// engine's own statements, and the types Supabase's command line writes for it.
//
//   node catalogs.mjs            (supabase.sh up first) `shapes.sql`, `callables.sql` and what the story `types` makes, on the Supabase of
//                                the comparison
//   node catalogs.mjs teamboard <address of its database>    the sample of tools/supabase_to_api_maker_project, wherever it runs
import { execFileSync, spawnSync } from 'node:child_process'
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { own } from './place.mjs'
import { about } from './side.mjs'
import { MADE } from './stories/types.mjs'
import { versions } from './versions.mjs'

const crate = fileURLToPath(new URL('../../crates/am-supabase/', import.meta.url)), data = (name) => join(crate, 'tests/data', name)
/** A statement of the engine, as its source has it. */
const statement = (file, name) => new RegExp(`pub const ${name}: &str = r"([\\s\\S]*?)";`).exec(readFileSync(join(crate, 'src/rest', file), 'utf8'))[1]
const [program, ...first] = (process.env.SUPABASE_CLI ?? `npx --yes supabase@${versions.cli}`).split(' ')

/** What a database says of schemas : `<name>_catalog.json`, `<name>_more.json`, and the types Supabase writes. */
function take(name, schemas, address, types, ask, written = schemas) {
  const asked = `'{${schemas.join(',')}}'`
  for (const [file, text] of [['catalog', statement('schema.rs', 'CATALOG')], ['more', statement('types_ts.rs', 'MORE')]]) writeFileSync(data(`${name}_${file}.json`), `${ask(`prepare asked(text[]) as ${text.trim().replace(/;$/, '')}; execute asked(${asked})`).trim()}\n`)
  const made = execFileSync(program, [...first, 'gen', 'types', 'typescript', '--db-url', address, '--schema', written.join(','), '--agent=no'], { encoding: 'utf8', env: { ...process.env, SUPABASE_TELEMETRY_DISABLED: '1' }, stdio: ['ignore', 'pipe', 'inherit'] })
  // (Words of the command line itself may stand before the file.)
  writeFileSync(types, made.slice(made.indexOf('\nexport type Json')))
}

const psql = (args) => (text) => { const ran = spawnSync('docker', args, { input: `set client_min_messages = warning; ${text};`, encoding: 'utf8', maxBuffer: 1 << 28 }); if (ran.status) throw new Error(ran.stderr); return ran.stdout }
const [which, address] = process.argv.slice(2)
if (which === 'teamboard') {
  const golden = fileURLToPath(new URL('../supabase_to_api_maker_project/tests/golden/types/database.types.ts', import.meta.url))
  take('teamboard', ['public', 'graphql_public', 'reporting'], address, golden, psql(['exec', '-i', `am-db-${own('kit-teamboard')}`, 'psql', '-h', '127.0.0.1', '-U', 'postgres', '-qtA', '-v', 'ON_ERROR_STOP=1']), ['public', 'reporting'])
} else {
  const ask = psql(['exec', '-i', 'supabase_db_am-compat', 'psql', '-h', '127.0.0.1', '-U', 'postgres', '-qtA', '-v', 'ON_ERROR_STOP=1']), at = about('supabase').DB_URL
  const gone = 'drop schema if exists shapes, shapes_hidden, callables, callables_other, typed, typed_else cascade'
  for (const [name, schemas, made] of [['shapes', ['shapes']], ['callables', ['callables', 'callables_other', 'nowhere']], ['typed', ['typed', 'typed_else'], MADE]]) {
    ask(`${gone}; ${made ?? readFileSync(data(`${name}.sql`), 'utf8')}`)
    try { take(name, schemas, at, data(`${name}_types.ts`), ask) } finally { ask(gone) }
  }
}
console.log(`made anew : ${data('')}`)
