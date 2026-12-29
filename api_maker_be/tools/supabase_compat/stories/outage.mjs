// The database is away for a while : what an app is told by each service, and that everything answers again once it is back. The container
// of the database is stopped and started again : this story leaves everything as it was.
import { execFileSync } from 'node:child_process'
import { PROJECT } from '../place.mjs'
import { pause } from '../side.mjs'

export default async function outage(side) {
  const container = side.name === 'supabase' ? 'supabase_db_am-compat' : `am-db-${PROJECT}`, docker = (...words) => execFileSync('docker', words, { stdio: 'ignore' })
  const probe = { 'Accept-Profile': 'probe', 'Content-Profile': 'probe' }, mail = `out-${side.run}@example.com`, PW = 'Passw0rd!'
  /** What an answer says to a program : its status and its code. (The words name the machine and the driver.) */
  const code = (said) => (said && typeof said === 'object' ? { code: said.code ?? said.error_code ?? said.error ?? null, statusCode: said.statusCode } : typeof said === 'string' ? said.slice(0, 80) : said)
  const signed = await side.ask(null, 'POST', '/auth/v1/signup', { body: { email: mail, password: PW } }), user = signed.json?.access_token, refresh = signed.json?.refresh_token
  await side.ask(null, 'POST', '/storage/v1/bucket', { as: 'service', body: { name: `out${side.run}`, public: true } }); await side.ask(null, 'POST', `/storage/v1/object/out${side.run}/a.txt`, { as: 'service', body: 'one', headers: { 'content-type': 'text/plain' } })
  const asks = [
    ['rows', 'GET', '/rest/v1/authors?select=id&order=id', { headers: probe }], ['the head of rows', 'HEAD', '/rest/v1/authors?select=id', { headers: probe }], ['rows of a user', 'GET', '/rest/v1/authors?select=id&order=id', { headers: probe, as: user }], ['a write', 'POST', '/rest/v1/no_key', { headers: probe, body: { n: 9 } }], ['a function', 'POST', '/rest/v1/rpc/add_them', { headers: probe, body: { a: 1, b: 2 } }], ['a table which is not there', 'GET', '/rest/v1/nowhere', { headers: probe }], ['a request which is wrong', 'GET', '/rest/v1/authors?select=id&id=x.1', { headers: probe }], ['the document', 'GET', '/rest/v1/', { headers: probe, as: 'service' }], ['GraphQL', 'POST', '/graphql/v1', { body: { query: '{ __typename }' } }],
    ['the state of Auth', 'GET', '/auth/v1/health'], ['its settings', 'GET', '/auth/v1/settings'], ['a user', 'GET', '/auth/v1/user', { as: user }], ['a sign-in', 'POST', '/auth/v1/token?grant_type=password', { body: { email: mail, password: PW } }], ['a sign-up', 'POST', '/auth/v1/signup', { body: { email: `two-${mail}`, password: PW } }], ['a refresh', 'POST', '/auth/v1/token?grant_type=refresh_token', { body: { refresh_token: refresh } }], ['the users', 'GET', '/auth/v1/admin/users', { as: 'service' }], ['a sign-up which is wrong', 'POST', '/auth/v1/signup', { body: { email: 'nope', password: PW } }],
    ['buckets', 'GET', '/storage/v1/bucket', { as: 'service' }], ['a file', 'GET', `/storage/v1/object/out${side.run}/a.txt`, { as: 'service' }], ['a public file', 'GET', `/storage/v1/object/public/out${side.run}/a.txt`], ['a list', 'POST', `/storage/v1/object/list/out${side.run}`, { as: 'service', body: { prefix: '' } }], ['an upload', 'POST', `/storage/v1/object/out${side.run}/b.txt`, { as: 'service', body: 'two', headers: { 'content-type': 'text/plain' } }], ['the state of Storage', 'GET', '/storage/v1/health', { as: 'service' }],
  ]
  const all = async (when, options = {}) => { for (const [step, method, path, more = {}] of asks) await side.ask(`${step}, ${when}`, method, path, { keep: ['content-type', 'retry-after'], ...options, ...more }) }
  const ok = async (path, more) => { for (let time = 0; time < 120; time++) { const got = await side.ask(null, 'GET', path, more).catch(() => ({ status: 0 })); if (got.status === 200) return true; await pause(500) } return false }
  const rows = () => ok('/rest/v1/authors?select=id&limit=1', { headers: probe })
  await side.sql("create or replace function probe.sleeps(seconds int) returns int language sql volatile as $$ select seconds from pg_sleep(seconds) $$; grant execute on function probe.sleeps(int) to anon, authenticated, service_role; notify pgrst, 'reload schema'")
  await ok('/rest/v1/rpc/sleeps?seconds=0', { headers: probe })
  /** A statement which runs while something ends it. (As the server : no time is set for its statements.) */
  const during = async (step, end) => { const told = side.ask(step, 'POST', '/rest/v1/rpc/sleeps', { as: 'service', headers: probe, body: { seconds: 20 }, keep: ['retry-after'], shape: (said) => ({ code: said?.code, message: said?.message }) }); await pause(1500); await end(); await told }
  await during('a statement, somebody ends its session', () => side.sql("select count(pg_terminate_backend(pid)) from pg_stat_activity where pid <> pg_backend_pid() and state = 'active' and query ilike '%sleeps%'", 'supabase_admin')); await rows()
  await during('a statement, the database is killed', () => docker('kill', container)); docker('start', container); side.forget(); await rows(); await side.sql('drop function probe.sleeps(int)')
  docker('stop', container)
  // (A connection which waited in the pool says first why it ended, on whichever of them a request comes : those are asked away.)
  for (let time = 0; time < 12; time++) await side.ask(null, 'GET', '/rest/v1/authors?select=id&limit=1', { headers: probe })
  try { await all('the database away', { shape: code }) } finally { docker('start', container) }
  side.forget()
  // It is back : each service answers again, without anybody starting it.
  side.note('they answer again', [await ok('/rest/v1/authors?select=id&limit=1', { headers: probe }), await ok('/auth/v1/user', { as: user }), await ok('/storage/v1/bucket', { as: 'service' }), await ok('/rest/v1/authors?select=id&id=eq.1', { headers: probe })])
  // (Realtime is not asked here, and the next story may need it : a socket opens again.)
  const opens = () => new Promise((done) => { const socket = new WebSocket(`${side.base.replace('http', 'ws')}/realtime/v1/websocket?apikey=${side.anon}&vsn=1.0.0`); socket.onopen = () => { socket.close(); done(true) }; socket.onerror = () => done(false) })
  for (let time = 0; time < 120 && !(await opens()); time++) await pause(500)
  await side.ask('rows, after it', 'GET', '/rest/v1/authors?select=id&order=id', { headers: probe }); await side.ask('a file, after it', 'GET', `/storage/v1/object/out${side.run}/a.txt`, { as: 'service' }); await side.ask('a sign-in, after it', 'POST', '/auth/v1/token?grant_type=password', { body: { email: mail, password: PW }, shape: ({ user } = {}) => user?.email })
}
