#!/usr/bin/env node
// Is there a newer Supabase than the one API Maker is compared with, and what does it change ?
//
//   node watch.mjs              the newest versions beside the ones of versions.json. Ends with 1 when one is newer
//   node watch.mjs --sources    fetch the sources of the newest ones as well, and say what is new in them : an address of Auth, a setting, a
//                               method of supabase-js, … which the lists (crates/am-supabase/surface) do not name yet
//   node watch.mjs --compare    start the newest one as well, tell every story to it and to the engine, and say what is not the same any
//                               more. (engine.sh up first. The images are pulled : about 3 GB the first time.)
//
// What it finds is work : a line of a list with its state, the case in a story, the change in the engine, then the new versions in
// versions.json and `run.mjs --record`.
import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { dir } from './side.mjs'
import { versions } from './versions.mjs'

const here = fileURLToPath(new URL('.', import.meta.url)), wants = (name) => process.argv.includes(name)
const get = async (address) => { const got = await fetch(address); if (!got.ok) throw new Error(`${address} : ${got.status}`); return got.text() }
const newestOf = async (name) => JSON.parse(await get(`https://registry.npmjs.org/${name}/latest`)).version

/** What the command line calls the services in the file which names their images. */
const SERVICES = { gotrue: 'gotrue', rest: 'postgrest', storage: 'storage', realtime: 'realtime', 'edge-runtime': 'edgeruntime', postgres: 'pg' }

const cli = await newestOf('supabase'), supabase_js = `v${await newestOf('@supabase/supabase-js')}`
const images = await get(`https://raw.githubusercontent.com/supabase/cli/v${cli}/apps/cli/src/shared/services/Dockerfile`)
const image = (alias) => images.match(new RegExp(`^FROM [^\\s:]+:(\\S+) AS ${alias}$`, 'm'))?.[1] ?? (() => { throw new Error(`supabase/cli v${cli} names no image ${alias} any more : look at its list of images`) })()
const newest = { cli, services: Object.fromEntries(Object.entries(SERVICES).map(([name, alias]) => [name, image(alias)])), supabase_js }

const flat = ({ services, ...more }) => ({ ...more, ...services }), [ours, theirs] = [flat(versions), flat(newest)]
const newer = Object.keys(theirs).filter((name) => ours[name] !== theirs[name])
for (const name of Object.keys(theirs)) console.log(`${name.padEnd(13)} ${String(ours[name]).padEnd(14)} ${newer.includes(name) ? `newer : ${theirs[name]}` : 'the newest'}`)
if (!newer.length) { console.log('API Maker is compared with the newest Supabase.'); process.exit(0) }

const at = join(dir, 'newest'), file = join(at, 'versions.json'); mkdirSync(at, { recursive: true }); writeFileSync(file, `${JSON.stringify(newest, null, 1)}\n`)
const run = (program, words, options = {}) => spawnSync(program, words, { stdio: 'inherit', cwd: here, env: { ...process.env, AM_COMPAT_VERSIONS: file }, ...options }).status ?? 1

if (wants('--sources')) {
  const sources = join(at, 'sources'); rmSync(sources, { recursive: true, force: true }); mkdirSync(sources, { recursive: true })
  const repositories = { auth: ['auth', newest.services.gotrue], storage: ['storage', newest.services.storage], postgrest: ['postgrest', newest.services.rest], realtime: ['realtime', newest.services.realtime], 'supabase-js': ['supabase-js', supabase_js] }
  for (const [name, [repository, tag]] of Object.entries(repositories)) if (run('git', ['-c', 'advice.detachedHead=false', 'clone', '--quiet', '--depth', '1', '--branch', tag, `https://github.com/supabase/${repository}`.replace('supabase/postgrest', 'PostgREST/postgrest'), join(sources, name)])) process.exit(2)
  writeFileSync(join(sources, 'config.v1.json'), await get(`https://raw.githubusercontent.com/supabase/cli/v${cli}/apps/cli/schemas/config/v1.json`))
  run('node', ['surface.mjs', `--sources=${sources}`])
}
if (wants('--compare')) {
  if (!existsSync(join(dir, 'engine.json'))) { console.error('engine.sh up first'); process.exit(2) }
  run('./supabase.sh', ['down']); if (run('./supabase.sh', ['up'])) process.exit(2)
  run('node', ['run.mjs', '--show']); run('./supabase.sh', ['down'])
}
process.exit(1)
