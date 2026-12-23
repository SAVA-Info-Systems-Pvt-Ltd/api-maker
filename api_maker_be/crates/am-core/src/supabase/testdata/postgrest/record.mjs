// Asks PostgREST the requests below and adds its answers to answers.jsonl and headers.jsonl (a request of the same name
// is replaced), as the ones which are there were recorded : on the schema of shop.sql, `db-tx-end =
// commit-allow-override`, `db-aggregates-enabled`, 1000 rows at most.
//
//   docker run … supabase/postgres, shop.sql applied as supabase_admin, then PostgREST 16.7 with
//     PGRST_DB_SCHEMAS=shop,public PGRST_DB_ANON_ROLE=anon PGRST_DB_MAX_ROWS=1000 PGRST_DB_AGGREGATES_ENABLED=true
//     PGRST_DB_TX_END=commit-allow-override
//   node record.mjs <URL of PostgREST>
import { readFileSync, writeFileSync } from 'node:fs'
import { request as ask } from 'node:http'

const base = process.argv[2]
const get = (name, path, headers) => ({ name, method: 'GET', path, headers })
const post = (name, path, body, headers = {}) => ({ name, method: 'POST', path, headers: { 'Content-Type': 'application/json', ...headers }, body: JSON.stringify(body) })
const ONE = { Accept: 'application/vnd.pgrst.object+json' }
const requests = [
  get('rpc columns', '/rpc/found?word=o'),
  post('rpc columns by post', '/rpc/found', { word: 'o', most: 3 }),
  get('rpc columns select', '/rpc/found?word=o&select=id,Name'),
  get('rpc columns alias cast', '/rpc/found?word=o&select=what:kind,score::text,at'),
  get('rpc columns filter', '/rpc/found?word=o&kind=eq.task&id=gt.2'),
  get('rpc columns or', '/rpc/found?word=o&or=(score.gt.3,kind.eq.project)'),
  get('rpc columns order', '/rpc/found?word=o&order=score.desc.nullslast,id.desc'),
  get('rpc columns limit count', '/rpc/found?word=o&order=id&limit=2&offset=1', { Prefer: 'count=exact' }),
  get('rpc columns none', '/rpc/found?word=zzz'),
  get('rpc columns none counted', '/rpc/found?word=zzz', { Prefer: 'count=exact' }),
  get('rpc columns one of many', '/rpc/found?word=o', ONE),
  get('rpc columns one', '/rpc/found?word=Rocket', ONE),
  get('rpc columns as csv', '/rpc/found?word=o&select=id,kind', { Accept: 'text/csv' }),
  get('rpc columns unknown column', '/rpc/found?word=o&select=nothere'),
  get('rpc columns unknown filter', '/rpc/found?word=o&nothere=eq.1'),
  get('rpc columns aggregate', '/rpc/found?word=o&select=kind,id.count()&order=kind'),
  get('rpc one column', '/rpc/ids_of?project=1'),
  post('rpc one column by post', '/rpc/ids_of', { project: 1 }),
  get('rpc one column order', '/rpc/ids_of?project=1&order=id.desc'),
  get('rpc out arguments', '/rpc/first_of?project=1'),
  post('rpc out arguments by post', '/rpc/first_of', { project: 2 }),
  get('rpc out arguments select', '/rpc/first_of?project=1&select=title'),
  get('rpc out arguments one', '/rpc/first_of?project=1', ONE),
  get('rpc out arguments nothing', '/rpc/first_of?project=99'),
  get('rpc one out argument', '/rpc/how_many'),
  post('rpc inout argument', '/rpc/squared', { n: 7 }),
  get('rpc inout argument by get', '/rpc/squared?n=7'),
  post('rpc set of out arguments', '/rpc/pairs', { n: 3 }),
  get('rpc a row in a column', '/rpc/whole?project=1&select=place,task'),
  get('rpc a value of a row in a column', '/rpc/whole?project=1&select=place,title:task->>title'),
  get('rpc a record', '/rpc/loose'),
  get('filters as a list', '/projects?select=id&id[0]=gte.1&id[1]=lte.2&order=id'),
  get('filters as a list without places', '/projects?select=id&id[]=eq.3'),
  get('filters as a list of an embedded table', '/projects?select=id,tasks(id)&tasks.id[0]=gte.1&tasks.id[1]=lte.2&order=id'),
  get('a name and more', '/projects?select=id&id!x=eq.1'),
  get('no name', '/projects?select=id&[0]=eq.1'),
  get('no name after a point', '/projects?select=id&id.=eq.1'),
  get('a tree with a list', '/projects?select=id&and=(id.gte.1,id[0].eq.1)'),
  get('a tree with no name', '/projects?select=id&or=(id.eq.1,[0].eq.1)'),
  get('a tree in a tree with a list', '/projects?select=id&not.and=(id.gte.1,or(id.eq.1,id[1].eq.2))'),
  get('array item', '/boxes?select=id,sizes->0,last:words->>1&order=id'),
  get('row value', '/boxes?select=id,owner->>name&order=id'),
  get('array item filter', '/boxes?select=id&sizes->0=eq.3'),
  get('row value filter', '/boxes?select=id&owner->>name=eq.Globex'),
  get('row value order', '/boxes?select=id&order=owner->>name.desc.nullslast'),
  get('array and row', '/boxes?select=*&order=id'),
  get('array item in or', '/boxes?select=id&or=(sizes->0.eq.7,owner->>country.eq.IN)&order=id'),
  get('array item cast', '/boxes?select=id,first:words->0::text&order=id'),
  get('array item of no column', '/boxes?select=id,nothere->0'),
]

const lines = (name) => readFileSync(new URL(name, import.meta.url), 'utf8').split('\n').filter(Boolean)
const names = new Set(requests.map((request) => request.name))
const others = (name) => lines(name).filter((line) => !names.has(JSON.parse(line).name))
const answers = others('answers.jsonl')
const headers = others('headers.jsonl')
for (const request of requests) {
  // `fetch` sorts the headers : their order is compared too.
  const { reply, answer } = await new Promise((resolve, reject) => {
    const asking = ask(`${base}${encodeURI(request.path)}`, { method: request.method, headers: request.headers }, (reply) => {
      let answer = ''
      reply.setEncoding('utf8').on('data', (piece) => (answer += piece)).on('end', () => resolve({ reply, answer }))
    })
    asking.on('error', reject).end(request.body)
  })
  const heard = []
  for (let at = 0; at < reply.rawHeaders.length; at += 2) {
    const name = reply.rawHeaders[at].toLowerCase()
    if (!['server', 'date', 'content-length', 'connection', 'keep-alive', 'transfer-encoding'].includes(name)) heard.push([name, reply.rawHeaders[at + 1]])
  }
  answers.push(JSON.stringify({
    name: request.name, method: request.method, path: request.path,
    ...(Object.keys(request.headers ?? {}).length ? { headers: request.headers } : {}),
    ...(request.body ? { body: request.body } : {}),
    status: reply.statusCode, range: reply.headers['content-range'], type: reply.headers['content-type'], answer,
    ...(/count\(\)|sum\(\)/.test(request.path) ? { needs_aggregates: true } : {}),
  }))
  headers.push(JSON.stringify({ name: request.name, headers: heard }))
  console.log(`${reply.statusCode} ${request.name} : ${answer.slice(0, 150)}`)
}
writeFileSync(new URL('answers.jsonl', import.meta.url), `${answers.join('\n')}\n`)
writeFileSync(new URL('headers.jsonl', import.meta.url), `${headers.join('\n')}\n`)
