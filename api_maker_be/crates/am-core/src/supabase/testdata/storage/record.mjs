// Asks Supabase's Storage what the tests of `storage_answers_tests.rs` ask the engine, and writes its answers down :
//
//   policies.jsonl   every operation on a file, by somebody who is signed in, on buckets whose policies let them read (S), add (I),
//                    change (U) and delete (D) files, in every combination : what is answered, and which files are there after it
//   served.jsonl     how a file is given : by its type, whole, a part of it, or not again when the browser has it
//
//   supabase start                                                (storage-api 1.112.34 when it was recorded, 28 Dec 2026)
//   node record.mjs <URL of the API> <secret key> <publishable key> <container of the database>
import { execFileSync } from 'node:child_process'
import { writeFileSync } from 'node:fs'

const [, , api, secret, publishable, container] = process.argv
const sql = (text) => execFileSync('docker', ['exec', '-i', container, 'psql', '-qAt', '-v', 'ON_ERROR_STOP=1', '-U', 'postgres', '-d', 'postgres'], { input: text, encoding: 'utf8' }).trim()
const b64 = (text) => Buffer.from(text).toString('base64')
const run = Date.now().toString(36)

const EMAIL = `storage-${run}@example.com`
const PASSWORD = 'Sample-Passw0rd!'
const asServer = { apikey: secret, authorization: `Bearer ${secret}` }
const made = await (await fetch(`${api}/auth/v1/admin/users`, { method: 'POST', headers: { ...asServer, 'content-type': 'application/json' }, body: JSON.stringify({ email: EMAIL, password: PASSWORD, email_confirm: true }) })).json()
const session = await (await fetch(`${api}/auth/v1/token?grant_type=password`, { method: 'POST', headers: { apikey: publishable, 'content-type': 'application/json' }, body: JSON.stringify({ email: EMAIL, password: PASSWORD }) })).json()
const asPerson = { apikey: publishable, authorization: `Bearer ${session.access_token}` }

/** An answer : its status, its body as JSON or text. */
async function ask(method, path, headers, body) {
  const answer = await fetch(`${api}/storage/v1${path}`, { method, headers, body, redirect: 'manual' })
  const text = await answer.text()
  let said = text
  try { said = JSON.parse(text) } catch { /* as it came */ }
  return { status: answer.status, body: said, headers: answer.headers }
}
const must = (what, answer) => { if (answer.status >= 300) throw new Error(`${what} : ${answer.status} ${JSON.stringify(answer.body)}`); return answer }

// ───────────── what the policies let do
const TEXT = { 'content-type': 'text/plain' }
const JSON_TYPE = { 'content-type': 'application/json' }
const tus = (name, more = {}) => ({
  'tus-resumable': '1.0.0', 'upload-length': '3', 'content-type': 'application/offset+octet-stream',
  'upload-metadata': `bucketName ${b64('{bucket}')},objectName ${b64(name)},contentType ${b64('text/plain')}`, ...more,
})
const OPERATIONS = [
  ['upload', 'POST', '/object/{bucket}/new.txt', TEXT, 'new'],
  ['upload over a file', 'POST', '/object/{bucket}/there.txt', TEXT, 'new'],
  ['upsert', 'POST', '/object/{bucket}/new.txt', { ...TEXT, 'x-upsert': 'true' }, 'new'],
  ['upsert over a file', 'POST', '/object/{bucket}/there.txt', { ...TEXT, 'x-upsert': 'true' }, 'new'],
  ['update', 'PUT', '/object/{bucket}/there.txt', TEXT, 'new'],
  ['update what is not there', 'PUT', '/object/{bucket}/new.txt', TEXT, 'new'],
  ['link to upload', 'POST', '/object/upload/sign/{bucket}/new.txt', {}, undefined],
  ['link to upload over a file', 'POST', '/object/upload/sign/{bucket}/there.txt', {}, undefined],
  ['link to upsert', 'POST', '/object/upload/sign/{bucket}/new.txt', { 'x-upsert': 'true' }, undefined],
  ['link to upsert over a file', 'POST', '/object/upload/sign/{bucket}/there.txt', { 'x-upsert': 'true' }, undefined],
  ['resumable upload', 'POST', '/upload/resumable', tus('new.txt'), 'new'],
  ['resumable upload over a file', 'POST', '/upload/resumable', tus('there.txt'), 'new'],
  ['resumable upsert', 'POST', '/upload/resumable', tus('new.txt', { 'x-upsert': 'true' }), 'new'],
  ['resumable upsert over a file', 'POST', '/upload/resumable', tus('there.txt', { 'x-upsert': 'true' }), 'new'],
  ['move', 'POST', '/object/move', JSON_TYPE, '{"bucketId":"{bucket}","sourceKey":"there.txt","destinationKey":"moved.txt"}'],
  ['move what is not there', 'POST', '/object/move', JSON_TYPE, '{"bucketId":"{bucket}","sourceKey":"none.txt","destinationKey":"moved.txt"}'],
  ['move over a file', 'POST', '/object/move', JSON_TYPE, '{"bucketId":"{bucket}","sourceKey":"there.txt","destinationKey":"second.txt"}'],
  ['copy', 'POST', '/object/copy', JSON_TYPE, '{"bucketId":"{bucket}","sourceKey":"there.txt","destinationKey":"copied.txt"}'],
  ['copy over a file', 'POST', '/object/copy', JSON_TYPE, '{"bucketId":"{bucket}","sourceKey":"there.txt","destinationKey":"second.txt"}'],
  ['remove', 'DELETE', '/object/{bucket}', JSON_TYPE, '{"prefixes":["there.txt","none.txt"]}'],
  ['remove one', 'DELETE', '/object/{bucket}/there.txt', {}, undefined],
  ['remove one which is not there', 'DELETE', '/object/{bucket}/none.txt', {}, undefined],
  ['list', 'POST', '/object/list/{bucket}', JSON_TYPE, '{"prefix":"","limit":10}'],
  ['download', 'GET', '/object/authenticated/{bucket}/there.txt', {}, undefined],
  ['info', 'GET', '/object/info/{bucket}/there.txt', {}, undefined],
  ['link to read', 'POST', '/object/sign/{bucket}/there.txt', JSON_TYPE, '{"expiresIn":60}'],
  ['links to read', 'POST', '/object/sign/{bucket}', JSON_TYPE, '{"expiresIn":60,"paths":["there.txt","none.txt"]}'],
]
/** What is new in every run, by its kind. */
const kinds = (value, bucket) => JSON.parse(JSON.stringify(value ?? null)
  .replaceAll(bucket, '{bucket}').replaceAll(made.id, '<person>')
  .replace(/eyJ[\w-]+\.[\w-]+\.[\w-]+/g, '<token>')
  .replace(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g, '<id>')
  .replace(/\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?(Z|[+-]\d\d:\d\d)/g, '<time>')
  .replace(/\\"[0-9a-f]{32}\\"|\\"\w+-\w+\\"/g, '<etag>'))
const SETS = Array.from({ length: 16 }, (_, bits) => [...'SIUD'].filter((_, at) => bits & (1 << at)).join(''))
const COMMANDS = { S: 'select', I: 'insert', U: 'update', D: 'delete' }
const policies = await Promise.all(SETS.map(async (set) => {
  const bucket = `rec-${run}-${set.toLowerCase() || 'none'}`
  must('bucket', await ask('POST', '/bucket', { ...asServer, ...JSON_TYPE }, JSON.stringify({ id: bucket, name: bucket })))
  sql([...set].map((one) => `create policy "${bucket} ${one}" on storage.objects for ${COMMANDS[one]} to authenticated ${one === 'I' ? 'with check' : 'using'} (bucket_id = '${bucket}');`).join('\n') || 'select 1')
  const lines = []
  for (const [name, method, path, headers, body] of OPERATIONS) {
    // The same two files each time, of the server
    const left = JSON.parse(sql(`select coalesce(json_agg(name), '[]') from storage.objects where bucket_id = '${bucket}'`))
    if (left.length) must('clear', await ask('DELETE', `/object/${bucket}`, { ...asServer, ...JSON_TYPE }, JSON.stringify({ prefixes: left })))
    for (const file of ['there.txt', 'second.txt']) must(file, await ask('POST', `/object/${bucket}/${file}`, { ...asServer, ...TEXT }, 'old'))
    const own = Object.fromEntries(Object.entries(headers).map(([key, value]) => [key, value.replaceAll(b64('{bucket}'), b64(bucket))]))
    const answer = await ask(method, path.replaceAll('{bucket}', bucket), { ...asPerson, ...own }, body?.replaceAll('{bucket}', bucket))
    const after = JSON.parse(sql(`select coalesce(json_agg(name || case when owner_id = '${made.id}' then ' of the person' else '' end order by name), '[]') from storage.objects where bucket_id = '${bucket}'`))
    lines.push({ policies: set, name, method, path, headers, ...(body === undefined ? {} : { body }), status: answer.status, answer: kinds(answer.body, bucket), after })
  }
  sql([...set].map((one) => `drop policy "${bucket} ${one}" on storage.objects;`).join('\n') || 'select 1')
  return lines
}))
writeFileSync(new URL('policies.jsonl', import.meta.url), `${policies.flat().map((line) => JSON.stringify(line)).join('\n')}\n`)

// ───────────── how a file is given
const open = `rec-${run}-open`
must('bucket', await ask('POST', '/bucket', { ...asServer, ...JSON_TYPE }, JSON.stringify({ id: open, name: open, public: true })))
const SHOWN = ['content-type', 'content-length', 'content-range', 'accept-ranges', 'etag', 'last-modified', 'cache-control', 'content-disposition', 'content-security-policy', 'x-content-type-options', 'x-robots-tag', 'vary', 'expires']
const HUNDRED = 'a line of ten.'.padEnd(100, '0123456789')
const files = [
  ['page.html', 'text/html', '<h1>Hello</h1><script>alert(1)</script>'], ['page-utf8.html', 'text/html; charset=utf-8', '<h1>Hello</h1>'], ['drawing.svg', 'image/svg+xml', '<svg xmlns="http://www.w3.org/2000/svg"/>'],
  ['page.xhtml', 'application/xhtml+xml', '<html xmlns="http://www.w3.org/1999/xhtml"/>'], ['data.xml', 'text/xml', '<a/>'], ['feed.xml', 'application/xml', '<a/>'], ['data.json', 'application/json', '{"a":1}'],
  ['notes.txt', 'text/plain', HUNDRED], ['notes.md', 'text/markdown', '# Hello'], ['table.csv', 'text/csv', 'a,b'], ['picture.png', 'image/png', 'png'], ['paper.pdf', 'application/pdf', '%PDF-1.4'], ['film.mp4', 'video/mp4', 'mp4'],
  ['bytes.bin', 'application/octet-stream', 'bin'], ['style.css', 'text/css', 'a{}'], ['code.js', 'text/javascript', '1'], ['cached.txt', 'text/plain', 'cached', { 'cache-control': '31536000' }],
]
for (const [name, type, body, more] of files) must(name, await ask('POST', `/object/${open}/${name}`, { ...asServer, 'content-type': type, ...more }, body))
const served = []
const give = async (name, method, path, headers = {}, key = false) => {
  const whole = await fetch(`${api}/storage/v1${path.split('?')[0].replaceAll('{bucket}', open).replace('/authenticated/', '/public/')}`)
  await whole.arrayBuffer()
  const [etag, modified] = [whole.headers.get('etag'), whole.headers.get('last-modified')]
  const day = (days) => new Date(Date.parse(modified) + days * 86_400_000).toUTCString()
  const real = (text) => text.replaceAll('<etag>', etag).replaceAll('<modified>', modified).replaceAll('<the day before>', day(-1)).replaceAll('<the day after>', day(1))
  const answer = await fetch(`${api}/storage/v1${path.replaceAll('{bucket}', open)}`, { method, headers: { 'accept-encoding': 'identity', ...(key ? asPerson : {}), ...Object.fromEntries(Object.entries(headers).map(([one, value]) => [one, real(value)])) } })
  const text = Buffer.from(await answer.arrayBuffer()).toString('utf8')
  let said = text
  try { if (answer.status >= 400) said = JSON.parse(text) } catch { /* as it came */ }
  const told = Object.fromEntries(SHOWN.filter((one) => answer.headers.has(one)).map((one) => [one, answer.headers.get(one).replaceAll(etag, '<etag>').replaceAll(modified, '<modified>')]))
  served.push({ name, method, path, headers, ...(key ? { key } : {}), status: answer.status, answers: told, answer: said })
}
for (const [name, type] of files) for (const method of ['GET', 'HEAD']) await give(`${type}, ${method}`, method, `/object/public/{bucket}/${name}`)
for (const name of ['page.html', 'drawing.svg', 'notes.txt']) for (const download of ['?download', '?download=saved.txt']) await give(`${name}${download}`, 'GET', `/object/public/{bucket}/${name}${download}`)
const NOTES = '/object/public/{bucket}/notes.txt'
const CONDITIONS = [
  ...['bytes=0-9', 'bytes=90-', 'bytes=-10', 'bytes=-1000', 'bytes=0-1000', 'bytes=0-0', 'bytes=99-99', 'bytes=100-', 'bytes=200-300', 'bytes=5-2', 'bytes=0-1,4-5', 'bytes=', 'bytes=-', 'bytes=-0', 'items=0-1', 'BYTES=0-1', 'bytes=a-b', 'bytes = 0-1'].map((range) => ({ range })),
  ...['<etag>', 'W/<etag>', '*', '"another"', '"another", <etag>', '"another", W/<etag>', 'another'].map((one) => ({ 'if-none-match': one })),
  ...['<etag>', 'W/<etag>', '*', '"another"', '"another", <etag>'].map((one) => ({ 'if-match': one })),
  ...['if-modified-since', 'if-unmodified-since'].flatMap((name) => ['<modified>', '<the day before>', '<the day after>', 'yesterday'].map((one) => ({ [name]: one }))),
  { range: 'bytes=0-9', 'if-none-match': '<etag>' }, { range: 'bytes=0-9', 'if-none-match': '"another"' }, { range: 'bytes=0-9', 'if-match': '"another"' }, { range: 'bytes=0-9', 'if-match': '<etag>' },
  { range: 'bytes=0-9', 'if-range': '<etag>' }, { 'if-none-match': '"another"', 'if-modified-since': '<the day after>' }, { 'if-match': '<etag>', 'if-unmodified-since': '<the day before>' }, { range: 'bytes=200-', 'if-none-match': '<etag>' },
]
for (const headers of CONDITIONS) await give(Object.entries(headers).map((one) => one.join(' : ')).join(', '), 'GET', NOTES, headers)
for (const headers of [{ range: 'bytes=0-9' }, { 'if-none-match': '<etag>' }, { 'if-none-match': '"another"' }, { 'if-match': '"another"' }]) await give(`HEAD, ${Object.entries(headers).map((one) => one.join(' : ')).join(', ')}`, 'HEAD', NOTES, headers)
await give('a part of a download', 'GET', `${NOTES}?download=part.txt`, { range: 'bytes=0-9' })
await give('a page which did not change', 'GET', '/object/public/{bucket}/page.html', { 'if-none-match': '<etag>' })
await give('a file which is not there', 'GET', '/object/public/{bucket}/none.txt', { 'if-none-match': '*' })
writeFileSync(new URL('served.jsonl', import.meta.url), `${served.map((line) => JSON.stringify(line)).join('\n')}\n`)

for (const bucket of [open, ...SETS.map((set) => `rec-${run}-${set.toLowerCase() || 'none'}`)]) { await ask('POST', `/bucket/${bucket}/empty`, asServer); await ask('DELETE', `/bucket/${bucket}`, asServer) }
await fetch(`${api}/auth/v1/admin/users/${made.id}`, { method: 'DELETE', headers: asServer })
console.log(`${policies.flat().length} operations, ${served.length} ways to give a file`)
