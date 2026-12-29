// Letters of other languages in headers : what each service reads of them, and what a browser is told. One byte is one letter to Storage and to
// the functions, the Data API and Auth read UTF-8.
import { request } from 'node:http'

/** The bytes of a header, as text a header of node:http takes. */
const LETTERS = { 'latin letters': 'J\u00fcrgen', 'UTF-8': Buffer.from('J\u00fcrgen').toString('latin1'), 'signs of money': Buffer.from('5 €').toString('latin1'), 'a tab': 'a\tb', 'odd bytes': '\u00ff\u00fe', 'none of them': 'Ann' }

/** Asks with headers as they are, byte for byte. */
const ask = (url, { method = 'GET', headers = {}, body } = {}) => new Promise((done, fail) => {
  const asked = request(url, { method, headers }, (answer) => { const pieces = []; answer.on('data', (piece) => pieces.push(piece)); answer.on('end', () => done({ status: answer.statusCode, headers: answer.headers, text: Buffer.concat(pieces).toString() })) })
  asked.on('error', fail); asked.end(body)
})
const read = (text) => { try { return JSON.parse(text) } catch { return text } }

export default async function letters(side) {
  const S = { apikey: side.service, authorization: `Bearer ${side.said.SERVICE_ROLE_KEY}` }, { run } = side, b = `le${run}`, called = `letters_${run}`
  await side.sql(`create function public.${called}() returns jsonb language sql stable as $$ select current_setting('request.headers', true)::jsonb->'x-name' $$`)
  // (A policy tells nothing of what it reads : it lets a file in when it reads what the request says that it should.)
  await side.sql(`create function public.${called}_policy() returns boolean language sql as $$ select convert_from(decode(told->>'x-expected', 'hex'), 'UTF8') = told->>'x-name' from (select current_setting('request.headers', true)::jsonb as told) as headers $$`)
  await side.sql(`create policy "${called}" on storage.objects for insert to authenticated with check (bucket_id = '${b}' and public.${called}_policy()); notify pgrst, 'reload schema'`)
  await side.ask(null, 'POST', '/storage/v1/bucket', { as: 'service', body: { name: b, public: true } })
  const mail = `letters-${run}@example.com`, user = await side.ask(null, 'POST', '/auth/v1/admin/users', { as: 'service', body: { email: mail, password: 'a-long-password-1', email_confirm: true } })
  try {
    for (let tries = 0; tries < 50 && (await ask(`${side.base}/rest/v1/rpc/${called}`, { headers: S })).status !== 200; tries++) await new Promise((next) => setTimeout(next, 100))
    for (const [what, value] of Object.entries(LETTERS)) {
      const kept = await ask(`${side.base}/rest/v1/rpc/${called}`, { headers: { ...S, 'x-name': value } })
      side.note(`the Data API, ${what}`, [kept.status, read(kept.text)])
      const seen = await ask(`${side.base}/functions/v1/open?kind=letters`, { headers: { 'x-name': value } })
      side.note(`a function, ${what}`, [seen.status, seen.headers['x-seen'], seen.headers['x-name'], seen.text])
      const entered = await ask(`${side.base}/auth/v1/token?grant_type=password`, { method: 'POST', headers: { apikey: side.anon, 'content-type': 'application/json', 'user-agent': value }, body: JSON.stringify({ email: mail, password: 'a-long-password-1' }) })
      side.note(`Auth, ${what}`, [entered.status, await side.sql(`select user_agent from auth.sessions where user_id = '${user.json.id}' order by created_at desc limit 1`)])
      const token = read(entered.text).access_token
      for (const [read_as, expected] of [['one byte, one letter', value], ['as UTF-8', Buffer.from(value, 'latin1').toString()]]) {
        const name = `${what} ${read_as}`.replaceAll(/[ ,]+/g, '-')
        const put = await ask(`${side.base}/storage/v1/object/${b}/${name}`, { method: 'POST', headers: { apikey: side.anon, authorization: `Bearer ${token}`, 'content-type': 'text/plain', 'x-name': value, 'x-expected': Buffer.from(expected).toString('hex'), 'cache-control': value }, body: 'abc' })
        const got = await ask(`${side.base}/storage/v1/object/public/${b}/${name}`)
        side.note(`Storage, ${what}, a policy reads them ${read_as}`, [put.status, put.status < 300 ? null : read(put.text), got.status, got.headers['cache-control'], await side.sql(`select metadata->>'cacheControl' from storage.objects where bucket_id = '${b}' and name = '${name}'`)])
      }
    }
    for (const as of ['text/plain', 'text/plain;', 'text/plain; a=b', 'text/xml', 'application/rss+xml', 'application/javascript', 'text/vnd.wap.wml', 'text/css', 'TEXT/HTML', 'text/html; charset=latin1', 'text/html;  charset=x', 'text/html;charset', 'application/json', 'J\u00fcrgen/x', '']) {
      const typed = await ask(`${side.base}/functions/v1/open?kind=typed&as=${encodeURIComponent(as)}`)
      side.note(`a function answers « ${as} »`, [typed.status, typed.headers['content-type'] ?? null])
    }
  } finally {
    await side.sql(`drop policy "${called}" on storage.objects; drop function public.${called}_policy(); drop function public.${called}(); notify pgrst, 'reload schema'`)
  }
}
