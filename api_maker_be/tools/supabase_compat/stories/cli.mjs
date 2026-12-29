// The command line : what each command does to a database, to the files of a project and to Storage. Its words are its own on each side ;
// whether it ended well, and what is there afterwards, is compared. The database is made again at the end : this story leaves nothing.
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { commandLine } from '../kit/cli.mjs'
import { sorted } from '../side.mjs'

/** The claims of a token, its times as what lies between them. */
function claims(text) {
  const token = /eyJ[\w-]+\.[\w-]+\.[\w-]+/.exec(text)?.[0]
  if (!token) return 'no token'
  const [header, payload] = token.split('.').slice(0, 2).map((part) => JSON.parse(Buffer.from(part, 'base64url')))
  const { exp, iat, ...rest } = payload
  return sorted({ alg: header.alg, kid: header.kid, valid: exp - iat, ...rest })
}

export default async function cli(side) {
  const line = commandLine(side), here = mkdtempSync(join(tmpdir(), 'am-compat-cli-'))
  /** Runs a command and notes whether it ended well, and `shape` of what it wrote. */
  const run = async (step, words, { shape, ...more } = {}) => {
    const ran = await line.run(words, more)
    if (step) side.note(step, { ok: ran.ok, ...(shape ? { said: await shape(ran) } : {}) })
    return ran
  }
  const history = () => side.sql("select coalesce(string_agg(version || ' ' || coalesce(name, '-') || ' ' || cardinality(statements), ', ' order by version), 'none') from supabase_migrations.schema_migrations where version >= '20260201'")
  const migration = (name, text) => line.write(`migrations/${name}.sql`, text)
  const written = []
  const json = ({ out }) => { try { return sorted(JSON.parse(out)) } catch { return out.trim().split('\n').slice(0, 3) } }

  // ───────────── what a migration may hold : each pushed alone, then what the history and the database say
  const files = {
    '20260201000000_atomic': "-- a comment before\ncreate table public.cli_a (id int primary key, note text);\n/* another */\ncreate or replace function public.cli_two(a int) returns int language sql\nbegin atomic\n  select case when a > 1 then 1 else 2 end;\n  select a + 1;\nend;\ncreate function public.cli_ret(a int) returns int language sql return a * 2;\n",
    '20260201000100_transaction': "begin;\ninsert into public.cli_a values (1, 'x;y');\ncommit;\ninsert into public.cli_a values (2, 'z');\n",
    '20260201000200_index': 'create table public.cli_c (id int primary key, note text);\ncreate index concurrently cli_c_note on public.cli_c (note);\ninsert into public.cli_c values (1);\n',
    '20260201000300_vacuum': 'vacuum public.cli_a;\n',
    '20260201000400_enum': "create type public.cli_mood as enum ('a');\nalter type public.cli_mood add value 'b';\n",
    '20260201000500_enum_use': "alter type public.cli_mood add value 'c';\ninsert into public.cli_a values (3, ('c'::public.cli_mood)::text);\n",
    '20260201000600_comment': '-- nothing here\n',
    '20260201000700_empty': '',
    '20260201000800_path': "select set_config('search_path', '', false);\ncreate table cli_nowhere (id int);\n",
    '20260201000900_after': "create table cli_after (id int);\nnotify pgrst, 'reload schema';\n",
    '20260201001000_half': 'create index concurrently cli_c_two on public.cli_c (note, id);\nselect 1/0;\n',
    '20260201001100_block': "do $$ begin\n  perform 1; -- a ; in it\nend $$;\ncreate policy \"a ; b\" on public.cli_c for select using (note = ';');\n",
    '20260201001200_rolled_back': 'begin;\ncreate table public.cli_gone (id int);\nrollback;\n',
  }
  for (const [name, text] of Object.entries(files)) {
    migration(name, text); written.push(`migrations/${name}.sql`)
    const { ok } = await run(`push of ${name}`, ['db', 'push'])
    side.note(`the history after ${name}`, await side.sql(`select coalesce(string_agg(cardinality(statements)::text, ''), 'none') from supabase_migrations.schema_migrations where version = '${name.split('_')[0]}'`))
    if (!ok) line.remove(`migrations/${name}.sql`)
  }
  side.note('what they made', await side.sql("select string_agg(c.relkind::text || ' ' || c.relname, ', ' order by c.relname) from pg_class c where c.relname like 'cli\\_%'"))
  side.note('what they wrote', await side.sql("select string_agg(id || note, ', ' order by id) from public.cli_a"))
  side.note('the functions', await side.sql('select public.cli_two(4) || \' \' || public.cli_ret(4)'))
  side.note('the statements as they are kept', await side.sql("select statements::text from supabase_migrations.schema_migrations where version = '20260201000000'"))

  // ───────────── the list, one which is older, one without a file, and the history written right
  const listed = (ran) => json(ran).migrations?.filter(({ local, remote }) => (local || remote) >= '20260201').map(({ local, remote, time }) => [local, remote, time])
  await run('the list of the migrations', ['migration', 'list', '--output-format', 'json'], { shape: listed })
  migration('20260201000050_older', 'create table public.cli_older (id int);\n'); written.push('migrations/20260201000050_older.sql')
  await run('push with an older one', ['db', 'push']); await run('a dry run with an older one', ['db', 'push', '--dry-run']); await run('a dry run which includes all', ['db', 'push', '--dry-run', '--include-all']); side.note('a dry run changes nothing', await history())
  await run('the list with an older one', ['migration', 'list', '--output-format', 'json'], { shape: listed })
  await run('push which includes all', ['db', 'push', '--include-all']); await run('push of nothing', ['db', 'push']); side.note('the history with it', await history())
  await run('repair : reverted', ['migration', 'repair', '20260201000050', '20260201000900', '--status', 'reverted']); side.note('the history without them', await history())
  await run('repair : applied', ['migration', 'repair', '20260201000050', '20260201000900', '--status', 'applied']); side.note('the history with them again', await history())
  for (const [step, words] of [['no status', ['20260201000050']], ['another status', ['20260201000050', '--status', 'gone']], ['no version', ['abc', '--status', 'applied']], ['no file', ['20990101000000', '--status', 'applied']], ['none in the history', ['20990101000000', '--status', 'reverted']]]) await run(`repair : ${step}`, ['migration', 'repair', ...words])
  line.remove('migrations/20260201000050_older.sql')
  await run('push without the file of one it ran', ['db', 'push'])
  await run('fetch', ['migration', 'fetch', '--yes']); side.note('the files it wrote', ['20260201000000_atomic', '20260201000050_older', '20260201000100_transaction', '20260201000600_comment', '20260201001100_block'].map((name) => line.read(`migrations/${name}.sql`))); side.note('the file of a migration with no statement', line.read('migrations/20260201000700_empty.sql'))
  await run('a new one', ['migration', 'new', 'cli piped'], { input: 'select 1;\n' })
  const made = readdirSync(line.file('migrations')).find((name) => name.endsWith('_cli piped.sql'))
  side.note('what it holds', made ? [/^\d{14}_/.test(made), line.read(`migrations/${made}`)] : null); if (made) line.remove(`migrations/${made}`)

  // ───────────── the seed and the roles, by push
  line.write('seed.sql', "insert into public.cli_after values (6);\ninsert into public.cli_after values (7);\n"); line.write('roles.sql', `create role cli_role_${side.run};\n`)
  const sees = async () => `${await side.sql('select string_agg(id::text, \',\' order by id) from public.cli_after')} | ${await side.sql("select count(*) from pg_roles where rolname like 'cli\\_role%'")} | ${await side.sql("select coalesce(string_agg(path || ' ' || left(hash, 8), ', '), 'none') from supabase_migrations.seed_files")}`
  await run('push with a seed and roles, dry', ['db', 'push', '--include-seed', '--include-roles', '--dry-run']); await run('push with a seed and roles', ['db', 'push', '--include-seed', '--include-roles']); side.note('the seed ran', await sees())
  await run('the seed again', ['db', 'push', '--include-seed']); line.write('seed.sql', 'insert into public.cli_after values (8);\n'); await run('the seed which changed', ['db', 'push', '--include-seed']); side.note('its hash is noted only', await sees())

  // ───────────── statements
  const query = (step, words, more) => run(`query : ${step}`, ['db', 'query', ...words], more)
  await query('rows as JSON', ["select 1 as a, 'x' as b, null as c, 1.5::numeric as n, 9007199254740993::bigint as big, true as t, '{\"x\":[1]}'::jsonb as j, array[1,2] as l, array['a','b'] as m, 1.5::float8 as f, '10:00'::time as clock, gen_random_uuid() is null as u, 7::oid as o, int4range(1,3) as r", '-o', 'json'], { shape: json })
  await query('rows as CSV', ["select 1 as a, 'x' as b, null as c union all select 2, 'y,\"z', 'q' order by a", '-o', 'csv'], { shape: ({ out }) => out })
  await query('rows as a table', ["select 1 as a, 'x' as b, null as c union all select 22, E'y\\nz', 'q' order by a"], { shape: ({ out }) => out })
  await query('no row', ['select 1 as a where false'], { shape: ({ out }) => out })
  for (const [step, sql] of [['a table made', 'create table public.cli_q (id int)'], ['rows written', 'insert into public.cli_q values (1), (2)'], ['rows changed', 'update public.cli_q set id = 3'], ['rows deleted', 'delete from public.cli_q where id = 3'], ['an index', 'create unique index concurrently cli_q_id on public.cli_q (id)'], ['a function', 'create or replace function public.cli_q() returns int language sql as $$ select 1; $$'], ['a vacuum', 'vacuum public.cli_q'], ['a table dropped', 'drop table public.cli_q'], ['a mistake', 'selec 1'], ['a zero', 'select 1/0'], ['two statements', 'select 1; select 2']]) await query(step, [sql], { shape: ({ ok, out }) => (ok ? out : null) })
  await query('written and given', ['insert into public.cli_after values (9) returning id', '-o', 'json'], { shape: json }); await query('read only', ['select count(*)::int as n from public.cli_after', '--read-only', '-o', 'json'], { shape: json })
  await query('read only which writes', ['delete from public.cli_after', '--read-only']); await query('read only which hides a write', ['with gone as (delete from public.cli_after returning id) select * from gone', '--read-only']); side.note('nothing is deleted', await side.sql('select count(*) from public.cli_after'))
  await query('from the standard input', ['-o', 'json'], { input: 'select 5 as five;\n', shape: json }); writeFileSync(join(here, 'one.sql'), '-- one\nselect 6 as six\n'); await query('from a file', ['--file', join(here, 'one.sql'), '-o', 'json'], { shape: json }); await query('nothing', [])

  // ───────────── the types, the names, tokens and keys
  await run('the types', ['gen', 'types', '--lang', 'typescript', '-s', 'probe'], { shape: ({ out }) => out }); await run('the types of two schemas', ['gen', 'types', 'typescript', '--schema', 'public,probe'], { shape: ({ out }) => out.length })
  const names = ({ out }) => out.trim().split('\n').map((one) => one.split('=')[0]).filter((name) => !['INBUCKET_URL', 'STUDIO_URL'].includes(name)).sort()
  await run('status', ['status', '-o', 'env'], { shape: names }); await run('status with other names', ['status', '-o', 'env', '--override-name', 'api.url=MY_URL,auth.anon_key=MY_KEY', '--override-name', 'db.url=MY_DB'], { shape: names })
  await run('status as JSON', ['status', '-o', 'json', '--override-name', 'api.url=MY_URL'], { shape: (ran) => { const { MY_URL, API_URL } = json(ran); return { MY_URL, API_URL } } })
  const user = '7a1f3c52-5bd0-4c9b-9a3e-0b6f0c0a4d11'
  for (const [step, words] of [['a user', ['--role', 'authenticated', '--sub', user]], ['an anonymous user', ['--role', 'authenticated']], ['another role', ['--role', 'x', '--sub', 'y']], ['for a time', ['--role', 'a', '--valid-for', '1h5m']], ['until a time', ['--role', 'a', '--exp', '2030-01-01T00:00:00Z', '--valid-for', '2h']], ['with more claims', ['--role', 'authenticated', '--sub', user, '--payload', '{"aal":"aal2","role":"b"}']], ['no role', []], ['a time in numbers', ['--role', 'a', '--exp', '1893456000']], ['a duration without a unit', ['--role', 'a', '--valid-for', '5']], ['claims which are none', ['--role', 'a', '--payload', 'x']]]) await run(`a token : ${step}`, ['gen', 'bearer-jwt', ...words], { shape: ({ ok, out }) => (ok ? claims(out) : null) })
  const token = /eyJ[\w-]+\.[\w-]+\.[\w-]+/.exec((await line.run(['gen', 'bearer-jwt', '--role', 'service_role'])).out)?.[0]
  await side.ask('the API takes a token of it', 'GET', '/rest/v1/shelves?select=id&limit=1', { headers: { authorization: `Bearer ${token}`, 'accept-profile': 'probe' } })
  const keep = line.read('signing_keys.json'), kinds = () => JSON.parse(line.read('signing_keys.json')).map((key) => [key.alg, Object.keys(key).sort().join(' '), key.key_ops, key.use])
  await run('a key more', ['gen', 'signing-key', '--append']); await run('a key of RSA', ['gen', 'signing-key', '--append', '--algorithm', 'RS256']); side.note('the keys', kinds()); await run('a key of another kind', ['gen', 'signing-key', '--append', '--algorithm', 'HS256']); line.write('signing_keys.json', keep)

  // ───────────── the files of Storage
  writeFileSync(join(here, 'a.txt'), 'one'); line.write('cli_docs/a.txt', 'one'); line.write('cli_docs/sub/b b.json', '{"b":1}'); const docs = line.file('cli_docs')
  const storage = (step, words, more = { shape: ({ out }) => out.trim().split('\n').sort() }) => run(`storage : ${step}`, ['storage', ...words], more)
  await storage('the buckets', ['ls']); await storage('a file in', ['cp', join(here, 'a.txt'), 'ss:///from-settings/x/a.txt']); await storage('the same file again', ['cp', join(here, 'a.txt'), 'ss:///from-settings/x/a.txt'], {}); await storage('a folder in', ['cp', '-r', docs, 'ss:///from-settings/tree']); await storage('the folder again', ['cp', '-r', docs, 'ss:///from-settings/tree']); await storage('a folder to a bucket', ['cp', '-r', docs, 'ss:///from-settings'])
  for (const path of ['from-settings', 'from-settings/', 'from-settings/tree', 'from-settings/tree/', 'from-settings/none/', 'none/', 'fro']) await storage(`ls ${path}`, ['ls', `ss:///${path}`]); await storage('ls of everything', ['ls', '-r', 'ss:///']); await storage('ls of a folder and below', ['ls', '-r', 'ss:///from-settings/tree/'])
  side.note('what Storage knows of them', await side.sql("select string_agg(name || ' ' || (metadata->>'mimetype') || ' ' || (metadata->>'size') || ' ' || (metadata->>'cacheControl'), ', ' order by name) from storage.objects where bucket_id = 'from-settings' and name like 'tree/%'"))
  await storage('a file with a type', ['cp', join(here, 'a.txt'), 'ss:///from-settings/typed', '--content-type', 'text/markdown', '--cache-control', 'max-age=60'], {}); side.note('its type', await side.sql("select (metadata->>'mimetype') || ' ' || (metadata->>'cacheControl') from storage.objects where name = 'typed'"))
  await storage('a file into a new bucket', ['cp', '-r', join(here, 'a.txt'), 'ss:///cli-new/a.txt']); side.note('the new bucket', await side.sql("select name || ' ' || public from storage.buckets where name = 'cli-new'"))
  await storage('a file out', ['cp', 'ss:///from-settings/x/a.txt', join(here, 'back.txt')]); side.note('what came out', readFileSync(join(here, 'back.txt'), 'utf8')); await storage('a folder out', ['cp', '-r', 'ss:///from-settings/tree', join(here, 'down')]); side.note('what the folder holds', readdirSync(join(here, 'down'), { recursive: true }).sort())
  await storage('no such file out', ['cp', 'ss:///from-settings/none.txt', join(here, 'none.txt')], {}); await storage('no such file in', ['cp', join(here, 'none'), 'ss:///from-settings/none.txt'], {}); await storage('between buckets', ['cp', 'ss:///from-settings/x/a.txt', 'ss:///cli-new/b.txt'], {}); await storage('between folders', ['cp', here, join(here, 'x')], {}); await storage('an address which is none', ['ls', 's3://from-settings'], {}); await storage('no bucket', ['ls', 'ss://from-settings/x'], {})
  await storage('a file moved', ['mv', 'ss:///from-settings/x/a.txt', 'ss:///from-settings/y/c.txt']); await storage('a folder moved', ['mv', 'ss:///from-settings/tree', 'ss:///from-settings/moved'], {}); await storage('a folder moved, with -r', ['mv', '-r', 'ss:///from-settings/tree', 'ss:///from-settings/moved']); await storage('moved to another bucket', ['mv', 'ss:///from-settings/y/c.txt', 'ss:///cli-new/c.txt'], {}); await storage('nothing moved', ['mv', 'ss:///from-settings/none', 'ss:///from-settings/z'], {}); await storage('after the moves', ['ls', '-r', 'ss:///from-settings/'])
  await storage('a file deleted, nobody says yes', ['rm', 'ss:///from-settings/y/c.txt'], {}); await storage('a file deleted', ['rm', 'ss:///from-settings/y/c.txt', '--yes']); await storage('no such file deleted', ['rm', 'ss:///from-settings/none.txt', '--yes'], {}); await storage('a folder deleted, without -r', ['rm', 'ss:///from-settings/moved/', '--yes'], {}); await storage('a folder deleted', ['rm', '-r', 'ss:///from-settings/moved', '--yes']); await storage('no such folder deleted', ['rm', '-r', 'ss:///from-settings/none', '--yes'], {}); await storage('a bucket deleted', ['rm', '-r', 'ss:///cli-new', '--yes']); await storage('every bucket', ['rm', '-r', 'ss:///', '--yes'], {}); await storage('after the deletes', ['ls', '-r', 'ss:///'])
  await run('the buckets of the settings', ['seed', 'buckets', '--yes']); side.note('the bucket of the settings', await side.sql("select name || ' ' || public || ' ' || coalesce(file_size_limit::text, '-') from storage.buckets where name = 'from-settings'"))

  // ───────────── new files (Supabase's command line writes a new function into the settings too : they are put back)
  const settings = line.read('config.toml')
  await run('a new function', ['functions', 'new', 'cli-one']); await run('the same function again', ['functions', 'new', 'cli-one']); await run('a function with a wrong name', ['functions', 'new', '../x']); await run('a new test', ['test', 'new', 'cli']); side.note('they are there', [line.read('functions/cli-one/index.ts') !== null, line.read('tests/cli_test.sql') !== null])

  // ───────────── the tests of the database
  line.write('tests/cli_test.sql', "begin;\nselect plan(1);\nselect has_table('probe', 'shelves', 'it is there');\nselect * from finish();\nrollback;\n"); await run('the tests', ['test', 'db'])
  line.write('tests/fails_test.sql', "begin;\nselect plan(1);\nselect has_table('probe', 'nothing', 'it is not there');\nselect * from finish();\nrollback;\n"); await run('the tests with one which fails', ['test', 'db']); await run('one of them', ['test', 'db', line.file('tests/cli_test.sql')]); await run('no such test', ['test', 'db', line.file('tests/none.sql')])

  // ───────────── the database made again, up to a version and whole
  const again = async (step, words) => { await run(step, words); side.forget(); side.note(`${step} : the history`, await side.sql("select coalesce(string_agg(version, ',' order by version), 'none') from supabase_migrations.schema_migrations")); side.note(`${step} : the seed`, await side.sql("select coalesce(to_regclass('public.cli_seeded')::text, 'none')")) }
  for (const file of [...written, 'seed.sql', 'roles.sql', 'cli_docs', 'functions/cli-one', 'tests']) line.remove(file)
  line.write('seeds/one.sql', 'create table public.cli_seeded (id int);\n')
  await again('reset to a version', ['db', 'reset', '--version', '20260101000300', '--no-seed']); await again('down', ['migration', 'down', '--yes']); await again('reset without the last', ['db', 'reset', '--last', '1', '--sql-paths', 'seeds/one.sql'])
  await run('reset to no version', ['db', 'reset', '--version', '20250101000000']); await run('reset with both', ['db', 'reset', '--version', '20260101000300', '--last', '1']); await run('down by nothing', ['migration', 'down', '--last', '0', '--yes']); await run('down by too many', ['migration', 'down', '--last', '99', '--yes'])
  line.remove('seeds'); line.write('config.toml', settings)
  await again('reset', ['db', 'reset']); await run('start of the database', ['db', 'start'])
  rmSync(here, { recursive: true, force: true })
}
