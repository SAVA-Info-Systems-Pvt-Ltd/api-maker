// The commands of Supabase's command line which work on any PostgreSQL : API Maker hands them on to that program, told where its
// database is. The two databases came from the same migrations, so everything they say of them is the same.
import { cpSync, existsSync, mkdtempSync, readdirSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { commandLine } from '../kit/cli.mjs'
import { read } from '../lists.mjs'
import { OF_BOTH } from '../place.mjs'
import { sorted } from '../side.mjs'

/** The command line itself may have to be fetched. */
export const internet = true

export default async function handed(side) {
  const line = commandLine(side), here = mkdtempSync(join(tmpdir(), 'am-compat-cli-'))
  const run = async (step, words, shape, options) => { const ran = await line.run(words, options); side.note(step, { ok: ran.ok, ...(shape ? { said: shape(ran) } : {}) }); return ran }
  /** What was written, without what is said of the database and of the run. */
  const text = ({ out }) => out.trim(), json = ({ out }) => { try { return sorted(JSON.parse(out)) } catch { return out.trim().slice(0, 500) } }
  const migrations = () => readdirSync(line.file('migrations')).sort(), named = (name) => migrations().find((file) => file.endsWith(`_${name}.sql`))
  line.install()

  await run('diff', ['db', 'diff'], text); await run('lint', ['db', 'lint', '-s', 'probe', '--level', 'warning'], (ran) => { const said = json(ran); return Array.isArray(said) ? said.sort((a, b) => (a.function < b.function ? -1 : 1)) : said }); await run('dump of the schema', ['db', 'dump', '-s', 'probe,hooks'], text); await run('dump of the roles', ['db', 'dump', '--role-only'], text)
  await run('types of Go', ['gen', 'types', '--lang', 'go', '-s', 'probe'], text); await run('types of Python', ['gen', 'types', '--lang', 'python', '-s', 'probe'], text); await run('types of nothing', ['gen', 'types', '--lang', 'cobol'])
  await run('advisors', ['db', 'advisors'], (ran) => { const said = json(ran); return Array.isArray(said) ? said.map(({ name, detail }) => `${name} ${detail}`).sort() : said })
  for (const { name } of read('cli').filter(({ name }) => name.startsWith('inspect db '))) await run(name, name.split(' '))
  await run('inspect report', ['inspect', 'report', '--output-dir', join(here, 'report')]); side.note('the files of the report', readdirSync(join(here, 'report'), { recursive: true }).filter((name) => name.endsWith('.csv')).map((name) => name.split('/').at(-1)).sort()); await run('issues', ['issues'])
  await run('config validate', ['config', 'validate']); // (Each side has ports of its own : 214.. and 215..)
  await run('config convert', ['config', 'convert', '--dry-run'], (ran) => text(ran).replace(new RegExp(`\\b${OF_BOTH}(\\d\\d)\\b`, 'g'), '21-$1'))

  // A table somebody made by hand becomes a migration ; then all of them one.
  await side.sql('create table public.cli_by_hand (id int primary key, note text not null default \'x\'); alter table public.cli_by_hand enable row level security')
  await run('diff with a table made by hand', ['db', 'diff'], text); await run('diff into a file', ['db', 'diff', '-f', 'by_hand']); const file = named('by_hand'); side.note('the file of the diff', file ? line.read(`migrations/${file}`) : null)
  if (file) line.remove(`migrations/${file}`)
  await run('the schema as files', ['db', 'schema', 'declarative', 'generate', '--overwrite']); const files = (folder) => (existsSync(line.file(folder)) ? readdirSync(line.file(folder), { recursive: true }).filter((name) => name.endsWith('.sql')).sort() : []); side.note('the files of the schema', files('database').map((name) => [name, /cli_by_hand|probe/.test(name) ? line.read(`database/${name}`) : null]))
  await run('the schema against the migrations', ['db', 'schema', 'declarative', 'sync', '--name', 'by_files']); const synced = named('by_files'); side.note('the migration it made', synced ? line.read(`migrations/${synced}`) : null); if (synced) line.remove(`migrations/${synced}`)
  await run('pull', ['db', 'pull', 'pulled', '--yes'], undefined, { experimental: false }); const pulled = named('pulled'); side.note('the migration which was pulled', pulled ? line.read(`migrations/${pulled}`) : null); if (pulled) line.remove(`migrations/${pulled}`); line.remove('database')
  await run('squash', ['migration', 'squash', '--version', '20260101000400']); side.note('the files after it', migrations()); side.note('what they hold', migrations().map((name) => line.read(`migrations/${name}`)))
  rmSync(line.file('migrations'), { recursive: true }); cpSync(fileURLToPath(new URL('../project/supabase/migrations', import.meta.url)), line.file('migrations'), { recursive: true })
  await run('the database again', ['db', 'reset']); rmSync(here, { recursive: true, force: true })
}
