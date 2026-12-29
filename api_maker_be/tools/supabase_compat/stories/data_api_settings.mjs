// The settings of PostgREST which are said in the database (`alter role authenticator set pgrst.… = …`, `notify pgrst, 'reload config'`) :
// each is set, asked about, and taken back.
import { pause, signed, token } from '../side.mjs'

const KEEP = ['content-type', 'content-range', 'content-profile', 'preference-applied', 'proxy-status', 'www-authenticate', 'x-trace', 'location']

export default async function data_api_settings(side) {
  const PROBE = { 'Accept-Profile': 'probe' }
  const ask = (step, path, { method = 'GET', headers, ...more } = {}) => side.ask(step, method, `/rest/v1${path}`, { headers: { ...PROBE, ...headers }, keep: KEEP, sort: false, ...more })
  /** Sets some settings, and waits until PostgREST has read them. */
  const set = async (settings) => {
    for (const [name, value] of Object.entries(settings)) await side.sql(`alter role authenticator ${value === null ? `reset pgrst.${name}` : `set pgrst.${name} = '${value.replaceAll("'", "''")}'`}`)
    await side.sql("notify pgrst, 'reload config'")
    await side.sql("notify pgrst, 'reload schema'")
    await pause(1500)
  }
  /** What is asked while some settings are set. */
  const under = async (settings, tell) => {
    const before = Object.fromEntries(await Promise.all(Object.keys(settings).map(async (name) => [name, (await side.sql(`select substr(s, strpos(s, '=') + 1) from pg_roles r, unnest(r.rolconfig) s where r.rolname = 'authenticator' and s like 'pgrst.${name}=%'`)) || null])))
    await set(settings)
    try { await tell(Object.entries(settings).map(([name, value]) => `${name}=${value}`).join(', ')) } finally { await set(before) }
  }
  const count = (path) => ({ shape: (said) => (Array.isArray(said) ? said.length : said), ...path })
  const anon = await side.sql("select 1")
  side.note('the database answers', anon)

  await under({ db_max_rows: '3' }, async (as) => {
    await ask(`${as} : a read`, '/parts?select=id&order=id'); await ask(`${as} : an embedded list`, '/wholes?select=id,parts(id)&order=id&parts.order=id'); await ask(`${as} : a function`, '/rpc/many_books?min_pages=0&select=id'); await ask(`${as} : counted`, '/parts?select=id&order=id', { headers: { Prefer: 'count=exact' } }); await ask(`${as} : estimated`, '/parts?select=id&order=id', { headers: { Prefer: 'count=estimated' } })
    await ask(`${as} : a write`, '/authors?select=id', { method: 'POST', body: [{ id: 81, name: 'a' }, { id: 82, name: 'a' }, { id: 83, name: 'a' }, { id: 84, name: 'a' }], headers: { 'Content-Profile': 'probe', Prefer: 'return=representation, tx=rollback' } })
  })
  await under({ db_max_rows: '' }, async (as) => { await ask(`${as} : more rows than before`, '/parts?select=id', count()) })
  await under({ db_aggregates_enabled: 'false' }, async (as) => { await ask(`${as} : an aggregate`, '/books?select=pages.sum()'); await ask(`${as} : an older count`, '/authors?select=id,books(count)&order=id') })
  await under({ db_plan_enabled: 'false' }, async (as) => { await ask(`${as} : a plan`, '/authors?select=id', { headers: { Accept: 'application/vnd.pgrst.plan+json' } }) })
  for (const way of ['commit', 'rollback', 'rollback-allow-override', 'commit-allow-override']) await under({ db_tx_end: way }, async (as) => {
    const write = (name, prefer) => ask(`${as} : ${name}`, '/no_key', { method: 'POST', body: { n: 777, t: side.run }, headers: { 'Content-Profile': 'probe', Prefer: `return=representation${prefer}` } })
    await write('a write', ''); await write('a write, tx=rollback', ', tx=rollback'); await write('a write, tx=commit', ', tx=commit'); await write('a write, tx=commit, strict', ', tx=commit, handling=strict')
    side.note(`${as} : what stayed`, await side.sql(`delete from probe.no_key where t = '${side.run}' returning n`))
    await ask(`${as} : a function which writes`, '/rpc/changes_it', { method: 'POST', body: {}, headers: { 'Content-Profile': 'probe' } })
  })
  for (const mode of ['ignore-privileges', 'disabled', 'follow-privileges']) await under({ openapi_mode: mode }, async (as) => {
    const names = (said) => (said?.paths ? Object.keys(said.paths).sort() : said)
    await ask(`${as} : a visitor`, '/', { shape: names }); await ask(`${as} : a visitor, the schema of Auth`, '/', { headers: { 'Accept-Profile': 'auth' }, shape: names }); await ask(`${as} : the server`, '/', { as: 'service', shape: names })
  })
  await under({ openapi_server_proxy_uri: 'https://api.example.com/v2', openapi_security_active: 'true' }, async (as) => { await ask(`${as} : where it is`, '/', { shape: ({ host, basePath, schemes, security, securityDefinitions }) => ({ host, basePath, schemes, security, securityDefinitions }) }) })
  await under({ db_root_spec: 'probe.as_json' }, async (as) => { await ask(`${as} : the root`, '/') })
  await under({ db_schemas: 'probe, public', db_extra_search_path: 'extensions' }, async (as) => {
    await ask(`${as} : no schema said`, '/authors?select=id&id=eq.1', { headers: { 'Accept-Profile': undefined } }); await ask(`${as} : the second one`, '/heard?limit=0', { headers: { 'Accept-Profile': 'public' } }); await ask(`${as} : one which is not among them`, '/x', { headers: { 'Accept-Profile': 'graphql_public' } })
    await side.sql("create or replace function probe.where_it_looks() returns text language sql stable as $$ select current_setting('search_path') $$; grant execute on function probe.where_it_looks() to anon; notify pgrst, 'reload schema'"); await pause(1200); await ask(`${as} : where a function looks`, '/rpc/where_it_looks')
  })
  await under({ db_anon_role: 'authenticated' }, async (as) => { await ask(`${as} : who a visitor is`, '/rpc/who_asks', { shape: ({ role }) => role }) })
  const own = 'another-secret-of-at-least-32-characters-of-text'
  await under({ jwt_aud: 'probe-app' }, async (as) => {
    await ask(`${as} : a token of another audience`, '/authors?select=id&id=eq.1', { as: signed({ sub: '1' }) }); await ask(`${as} : a token of this one`, '/authors?select=id&id=eq.1', { as: signed({ sub: '1', aud: 'probe-app' }) }); await ask(`${as} : a token of several`, '/authors?select=id&id=eq.1', { as: signed({ sub: '1', aud: ['x', 'probe-app'] }) }); await ask(`${as} : a token without one`, '/authors?select=id&id=eq.1', { as: signed({ sub: '1', aud: undefined }) }); await ask(`${as} : the key`, '/authors?select=id&id=eq.1')
  })
  for (const [path, claims] of [['.app.role', { app: { role: 'service_role' } }], ['.roles[0]', { roles: ['service_role', 'x'] }], ['."https://x/role"', { 'https://x/role': 'service_role' }], ['.nope', {}], ['nonsense', {}]]) await under({ jwt_role_claim_key: path }, async (as) => { await ask(`${as} : the role of a token`, '/rpc/who_asks', { as: signed({ sub: '1', ...claims }), shape: (said) => said?.role ?? said }); await ask(`${as} : the role of the key`, '/rpc/who_asks', { as: 'service', shape: (said) => said?.role ?? said }) })
  await under({ jwt_secret: own }, async (as) => { await ask(`${as} : a token signed with it`, '/rpc/who_asks', { as: token({ sub: '1' }, own), shape: (said) => said?.role ?? said }); await ask(`${as} : a token signed with the one of before`, '/rpc/who_asks', { as: token({ sub: '1' }, side.secret), shape: (said) => said?.role ?? said }) })
  await under({ server_timing_enabled: 'true' }, async (as) => {
    for (const [name, path, more] of [['a read', '/authors?select=id&id=eq.1'], ['the options', '/authors', { method: 'OPTIONS' }], ['an error', '/nope'], ['a function', '/rpc/greet']]) { const got = await side.ask(null, more?.method ?? 'GET', `/rest/v1${path}`, { headers: PROBE }); side.note(`${as} : ${name}`, (got.headers.get('server-timing') ?? 'none').replace(/dur=[\d.]+/g, 'dur=<n>')) }
  })
  await under({ server_trace_header: 'X-Trace' }, async (as) => { await ask(`${as} : a request which has it`, '/authors?select=id&id=eq.1', { headers: { 'X-Trace': 'abc' } }); await ask(`${as} : one which has not`, '/authors?select=id&id=eq.1') })
  await under({ url_use_legacy_target_names: 'false' }, async (as) => { await ask(`${as} : a name behind an alias`, '/authors?select=id,b:books(id)&books.id=eq.1&order=id'); await ask(`${as} : its alias`, '/authors?select=id,b:books(id)&b.id=eq.1&order=id'); await ask(`${as} : a name which is not there`, '/authors?select=id,b:books(id)&nope.id=eq.1&order=id') })
  await under({ client_error_verbosity: 'minimal' }, async (as) => { await ask(`${as} : an error of PostgREST`, '/nope'); await ask(`${as} : an error of the database`, '/authors?id=eq.x'); await ask(`${as} : an error of the query`, '/authors?id=nope.1') })
  await under({ db_hoisted_tx_settings: 'work_mem' }, async (as) => { await ask(`${as} : the time limit of a function`, '/rpc/how_long_really') })
  await under({ db_pre_request: 'probe.before' }, async (as) => {
    await side.sql("create or replace function probe.before() returns void language plpgsql as $$ begin if current_setting('request.path', true) like '%/no_key' then raise sqlstate 'PT403' using message = 'not this one'; end if; perform set_config('response.headers', '[{\"X-Trace\": \"before\"}]', true); end $$; grant execute on function probe.before() to anon, authenticated, service_role"); await pause(300)
    await ask(`${as} : a read`, '/authors?select=id&id=eq.1'); await ask(`${as} : one it refuses`, '/no_key'); await ask(`${as} : a function`, '/rpc/greet')
  })
  await ask('after all of them : a read', '/authors?select=id&id=eq.1'); await side.sql('drop function probe.before()')
}
