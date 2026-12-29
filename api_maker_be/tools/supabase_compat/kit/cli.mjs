// The command line of a side : Supabase's own, or `api_maker_be project supabase`, run on the copy of the project that side was
// started from.
import { spawn } from 'node:child_process'
import { chmodSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { port } from '../place.mjs'
import { dir } from '../side.mjs'
import { versions } from '../versions.mjs'
import { command } from './asked.mjs'

const engine = process.env.AM_COMPAT_ENGINE ?? fileURLToPath(new URL('../../../target/debug/api_maker_be', import.meta.url))

export function commandLine(side) {
  const at = join(dir, side.name), isSupabase = side.name === 'supabase'
  const supabase = process.env.SUPABASE_CLI ?? `npx --yes supabase@${versions.cli}`
  const [program, ...first] = isSupabase ? supabase.split(' ') : [engine, 'project', 'supabase']
  // (Asked by a program of an AI, Supabase's command line answers in another shape.)
  const last = ['--agent=no', ...(isSupabase ? ['--workdir', at] : [`--dir=${join(at, 'api_maker')}`])]
  const file = (path) => join(at, 'supabase', path)
  // (A command may start the services again : the provider of the stories is where supabase.sh and engine.sh say it.)
  const provider = `http://${isSupabase ? 'host.docker.internal' : '127.0.0.1'}:${port(600)}`
  return {
    /** The app gets Supabase's command line as `npm install supabase --save-dev` brings it. */
    install: () => {
      const bin = join(at, 'node_modules', '.bin', 'supabase')
      mkdirSync(dirname(bin), { recursive: true }); writeFileSync(bin, `#!/bin/sh\nexec ${supabase} "$@"\n`); chmodSync(bin, 0o755)
    },
    /** Runs a command : whether it ended well, and what it wrote. `input` : what another program would write into it. `experimental` : several
     * commands of Supabase's command line want to be told that they are tried, and `db pull` that it is not. */
    run: (words, { input = '', experimental = true } = {}) => new Promise((done) => {
      command(words)
      const env = { ...process.env, SUPABASE_TELEMETRY_DISABLED: '1', DO_NOT_TRACK: '1', AM_COMPAT_PROVIDER: provider, AM_COMPAT_REALM: `${provider}/realms/one` }
      const ran = spawn(program, [...first, ...words, ...last, ...(isSupabase && experimental ? ['--experimental'] : [])], { cwd: at, env, stdio: ['pipe', 'pipe', 'pipe'] })
      const said = { out: '', err: '' }
      for (const [stream, name] of [[ran.stdout, 'out'], [ran.stderr, 'err']]) { stream.setEncoding('utf8'); stream.on('data', (part) => (said[name] += part)) }
      ran.on('close', (code) => done({ ok: code === 0, ...said })); ran.stdin.end(input)
    }),
    /** The files of `supabase/`. */
    write: (path, text) => { mkdirSync(dirname(file(path)), { recursive: true }); writeFileSync(file(path), text) },
    read: (path) => (existsSync(file(path)) ? readFileSync(file(path), 'utf8') : null),
    remove: (path) => rmSync(file(path), { recursive: true, force: true }),
    file,
  }
}
