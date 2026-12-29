#!/usr/bin/env node
// Supabase's own tests of its clients, unchanged, against API Maker : each package's Supabase project is moved to API Maker by its own
// command and started, then the package's tests run against it. (One thing is changed in them : the port 54321 of a local Supabase, so
// that one which runs on this machine is left alone.)
//
//   node clients.mjs get                    fetch supabase-js and the tests of Realtime at the versions of versions.json, and build them
//   node clients.mjs                        run them all
//   node clients.mjs auth-js realtime       run these : postgrest-js, storage-js, auth-js, supabase-js, functions, realtime
//
// AM_COMPAT_ENGINE : the program of the engine (default : target/debug/api_maker_be of this repository). AM_COMPAT_DIR : where the
// projects live. AM_COMPAT_UPSTREAM : where the sources are (default : upstream/ of that folder). different.json names the tests which
// can not pass here, each with its reason. Ends with 1 when another one fails.
import { spawnSync } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { forget } from './forget.mjs'
import { own, port } from './place.mjs'
import { dir } from './side.mjs'
import { versions } from './versions.mjs'

const here = fileURLToPath(new URL('.', import.meta.url))
const upstream = process.env.AM_COMPAT_UPSTREAM ?? join(dir, 'upstream')
const engine = process.env.AM_COMPAT_ENGINE ?? join(here, '../../target/debug/api_maker_be')
const core = join(upstream, 'supabase-js/packages/core'), e2e = join(upstream, 'realtime/test/e2e')
const PORT = port(600)
/** Runs a program ; its words are shown when it fails, or `quiet` gives them back. */
function run(program, args, options = {}) {
  const done = spawnSync(program, args, { encoding: 'utf8', maxBuffer: 1 << 28, ...options })
  if (done.error) throw done.error
  if (done.status !== 0 && !options.may_fail) throw new Error(`${program} ${args.join(' ')} : ${done.status}\n${(done.stdout + done.stderr).slice(-3000)}`)
  return done
}

/** The sources of the clients and their packages. */
function get() {
  mkdirSync(upstream, { recursive: true })
  const clone = (name, tag) => { if (!existsSync(join(upstream, name))) run('git', ['clone', '--quiet', '--depth', '1', '--branch', tag, `https://github.com/supabase/${name}`, join(upstream, name)]) }
  clone('supabase-js', versions.supabase_js)
  const cwd = join(upstream, 'supabase-js'), manager = JSON.parse(readFileSync(join(cwd, 'package.json'), 'utf8')).packageManager?.split('+')[0] ?? 'pnpm', filter = ['--filter', '@supabase/tracing...', '--filter', '@supabase/supabase-js...']
  run('npx', ['--yes', manager, 'install', '--ignore-scripts', '--frozen-lockfile', ...filter], { cwd })
  run('npx', ['--yes', manager, '-r', ...filter, 'run', 'build'], { cwd })
  clone('realtime', versions.services.realtime)
  run('npm', ['install', '--ignore-scripts', '--no-audit', '--no-fund', '--no-save'], { cwd: e2e })
}

/** Every file of a folder which is a test. */
const files = (folder) => readdirSync(folder, { recursive: true }).map((file) => join(folder, file)).filter((file) => !file.includes('node_modules') && /\.(ts|js|mjs|cjs)$/.test(file) && statSync(file).isFile())

/** Gives a project a name and ports of its own. */
export function own_ports(settings, name, first) {
  const lines = settings.split('\n').filter((line) => !/^project_id\s*=/.test(line))
  const set = (section, port) => {
    const head = lines.findIndex((line) => line.trim() === `[${section}]`)
    if (head < 0) return lines.push(`[${section}]`, `port = ${port}`)
    const next = lines.findIndex((line, at) => at > head && line.trim().startsWith('[')), end = next < 0 ? lines.length : next
    const there = lines.findIndex((line, at) => at > head && at < end && /^port\s*=/.test(line))
    if (there < 0) lines.splice(head + 1, 0, `port = ${port}`)
    else lines[there] = `port = ${port}`
  }
  const mail = lines.some((line) => line.trim() === '[inbucket]') ? 'inbucket' : 'local_smtp'
  for (const [section, more] of [['api', 0], ['db', 1], [mail, 2], ['studio', 3]]) set(section, first + more)
  return `project_id = "${name}"\n${lines.join('\n')}`
}

/** The tests of a package which runs jest. */
function jest(package_, args) {
  const cwd = join(core, package_), report = join(dir, `client-${package_}.report.json`)
  rmSync(report, { force: true })
  const done = run('npx', ['jest', ...args, '--runInBand', '--coverage=false', '--ci', '--silent', '--json', `--outputFile=${report}`], { cwd, may_fail: true })
  if (!existsSync(report)) return [{ name: 'jest itself', passed: false, why: (done.stdout + done.stderr).slice(-1500) }]
  return JSON.parse(readFileSync(report, 'utf8')).testResults.flatMap((file) =>
    file.assertionResults.length
      ? file.assertionResults.filter((test) => test.status === 'passed' || test.status === 'failed').map((test) => ({ name: test.fullName, passed: test.status === 'passed', why: test.failureMessages?.join('\n') }))
      : [{ name: file.name.split('/').pop(), passed: false, why: file.message }])
}

const last_line = (text) => JSON.parse(text.trim().split('\n').at(-1))
const suites = {
  'postgrest-js': { project: () => join(core, 'postgrest-js/test/supabase'), tests: () => jest('postgrest-js', ['--testPathIgnorePatterns=test/v12/']) },
  'storage-js': { project: () => join(core, 'storage-js/test/supabase'), tests: () => jest('storage-js', []) },
  'auth-js': { project: () => { run('node', ['test/generate-signing-keys.js'], { cwd: join(core, 'auth-js') }); return join(core, 'auth-js/test/supabase') }, tests: () => jest('auth-js', ['--config', 'jest.config.cli.js']) },
  'supabase-js': { project: () => join(core, 'supabase-js/supabase'), tests: () => jest('supabase-js', []) },
  // Its tests of Edge Functions are written for Deno : told to Node by a small stand-in. (Its functions import the client from an
  // address its own builds fill in : the published one of the same version here.)
  functions: { project: () => join(core, 'supabase-js/supabase'), settle: (folder) => {
    const file = join(folder, 'deno.json'), map = JSON.parse(readFileSync(file, 'utf8')), version = versions.supabase_js.slice(1)
    map.imports = Object.fromEntries(Object.keys(map.imports).filter((name) => !name.endsWith('/')).map((name) => [name, name.endsWith('/cors') ? `npm:@supabase/supabase-js@${version}/cors` : `npm:${name}@${version}`]))
    writeFileSync(file, JSON.stringify(map))
  }, tests: () => {
    const folder = join(core, 'supabase-js/test/deno'), tests = readdirSync(folder).filter((file) => file.endsWith('.test.ts')).map((file) => join(folder, file))
    return last_line(run('node', ['--no-warnings', join(here, 'deno_in_node.mjs'), ...tests], { may_fail: true, env: { ...process.env, SUPABASE_URL: `http://127.0.0.1:${PORT}` } }).stdout)
  } },
  // Realtime's own end-to-end suite, the loads too.
  realtime: { project: () => join(here, 'project/supabase'), tests: (said) => {
    const done = run('node', ['--experimental-strip-types', '--no-warnings', 'realtime-check.ts', '--env', 'local', '--url', said.API_URL, '--db-url', said.DB_URL, '--publishable-key', said.ANON_KEY, '--secret-key', said.SERVICE_ROLE_KEY, '--wait-time', '100', '--parallel', '--json'], { cwd: e2e, may_fail: true })
    if (!done.stdout.trim()) return [{ name: 'the suite itself', passed: false, why: done.stderr.slice(-1500) }]
    return Object.entries(JSON.parse(done.stdout).suites).flatMap(([suite, { tests }]) => tests.map((test) => ({ name: `${suite} : ${test.name}`, passed: test.passed, why: test.error })))
  } },
}

if (import.meta.filename === process.argv[1]) {
  const named = process.argv.slice(2)
  if (named[0] === 'get') { get(); process.exit(0) }
  const odd = named.find((name) => !suites[name])
  if (odd) { console.error(`${odd} is none of ${Object.keys(suites).join(', ')}`); process.exit(2) }
  if (!existsSync(join(core, 'supabase-js/dist')) || !existsSync(join(e2e, 'node_modules'))) get()
  for (const file of [...readdirSync(core).map((name) => join(core, name, 'test')).filter(existsSync).flatMap(files)]) {
    const text = readFileSync(file, 'utf8')
    if (text.includes('54321')) writeFileSync(file, text.replaceAll('54321', `${PORT}`))
  }
  const different = JSON.parse(readFileSync(join(here, 'different.json'), 'utf8'))
  let wrong = 0
  for (const name of named.length ? named : Object.keys(suites)) {
    const began = Date.now(), id = own(`am-client-${name}`), at = join(dir, id), project = join(at, 'api_maker')
    const remove = () => {
      if (existsSync(project)) run(engine, ['project', 'stop', `--dir=${project}`], { may_fail: true })
      run('docker', ['rm', '-f', '-v', `am-db-${id}`, `am-redis-${id}`], { may_fail: true })
      run('docker', ['volume', 'rm', `am-db-${id}`], { may_fail: true })
      forget(engine, project)
      rmSync(at, { recursive: true, force: true })
    }
    let results
    try {
      remove()
      mkdirSync(at, { recursive: true })
      cpSync(suites[name].project(), join(at, 'supabase'), { recursive: true })
      rmSync(join(at, 'supabase/.temp'), { recursive: true, force: true })
      suites[name].settle?.(join(at, 'supabase'))
      const settings = join(at, 'supabase/config.toml')
      writeFileSync(settings, own_ports(readFileSync(settings, 'utf8'), id, PORT))
      run(engine, ['project', 'supabase', 'import', '--db=fresh', '--no-git', '--no-archive', '--start', '--redis=docker', `--redis-port=${PORT + 4}`], { cwd: at })
      results = suites[name].tests(JSON.parse(run(engine, ['project', 'status', `--dir=${project}`, '-o', 'json']).stdout))
    } catch (error) {
      results = [{ name: 'the project', passed: false, why: String(error.message ?? error) }]
    } finally {
      remove()
    }
    const known = different[`client ${name}`] ?? {}, failed = results.filter((test) => !test.passed), unknown = failed.filter((test) => !known[test.name])
    console.log(`${name} : ${results.length - failed.length} of ${results.length} pass, ${failed.length - unknown.length} can not on purpose, ${unknown.length} fail (${((Date.now() - began) / 1000).toFixed(0)} s)`)
    for (const test of unknown) console.log(`- ${test.name}\n    ${String(test.why).replace(/\x1b\[[0-9;]*m/g, '').split('\n').filter((line) => line.trim() && !/^\s+at /.test(line)).slice(0, 8).join('\n    ').slice(0, 900)}`)
    wrong += unknown.length
  }
  process.exit(wrong ? 1 : 0)
}
