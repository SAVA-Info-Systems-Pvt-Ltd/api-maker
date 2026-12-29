// The type of a file : which ones an upload may name, on each way a file comes in, and what a browser is told when it asks for the file.
import { S3 } from '../kit/s3.mjs'

/** What is no type a request may have : Storage refuses it as the type of a request, and keeps it where a field says it. */
const NONE = ['text/plain; charset', 'text/plain; charset=', 'x', '', ' ', ';', '/', 'x/', '/x', 'a/b/c', 'a/b c', 'image/png, text/html', 'a/b;c=d,e/f', 'é/x', '€/x', 'a/b; c="d', 'a/b; c="d"e', 'a/b; c = d', 'x-text/html-x/y']
const TYPES = [...NONE, 'text/plain', 'text/plain;', 'text/plain; charset=utf-8', 'text/plain;charset="utf-8"', 'text/plain; a=b; c="d;e"', 'text/html', 'TEXT/HTML', 'text/html; charset=latin1', 'text/xml', 'text/css', 'text/csv', 'text/javascript', 'text/markdown', 'text/vnd.wap.wml', 'application/javascript', 'application/json', 'application/xml', 'application/rss+xml', 'application/xhtml+xml', 'application/pdf', 'application/octet-stream', 'image/svg+xml', 'image/png', 'image/PNG', 'image/*', '*/*', 'multipart/mixed', 'multipart/form-data', 'a/b; c="d\\"e"', 'a/b;;c=d', 'a/b ; c=d', 'text/plain; CHARSET=x', 'text/html ;charset=x', 'application/x-www-form-urlencoded', 'application/vnd.api+json', 'video/mp4; codecs="avc1.42E01E, mp4a.40.2"', `x/${'y'.repeat(300)}`]

export default async function types(side) {
  const b = `ty${side.run}`, S = { apikey: side.service }, at = `${side.base}/storage/v1`
  await side.ask(null, 'POST', '/storage/v1/bucket', { as: 'service', body: { name: b, public: true } })
  /** Sends a file, and asks for it. */
  const each = async (way, send) => {
    for (const [nr, type] of TYPES.entries()) {
      const name = `${way.replaceAll(' ', '-')}-${nr}`, got = await send(name, type).catch((error) => ({ status: `not sent : ${error.cause?.code ?? error.message}`, text: async () => '' })), said = await got.text()
      const read = got.status < 300 ? await fetch(`${at}/object/public/${b}/${name}`) : null; await read?.arrayBuffer()
      let body; try { body = JSON.parse(said) } catch { body = said }
      side.note(`${NONE.includes(type) ? 'no type, ' : ''}${way}, ${type.length > 80 ? 'a long one' : JSON.stringify(type)}`, { status: got.status, ...(got.status < 300 ? {} : { said: body?.message ?? body }), ...(read ? { given: read.headers.get('content-type'), kept: (await side.sql(`select metadata->>'mimetype' from storage.objects where bucket_id = '${b}' and name = '${name}'`)) } : {}) })
    }
  }
  await each('as it is', (name, type) => fetch(`${at}/object/${b}/${name}`, { method: 'POST', headers: { ...S, 'content-type': type }, body: new Uint8Array([97, 98, 99]) }))
  await each('in a form', (name, type) => { const form = new FormData(); form.append('cacheControl', '3600'); form.append('', new Blob(['abc'], { type }), 'x'); return fetch(`${at}/object/${b}/${name}`, { method: 'POST', headers: S, body: form }) })
  await each('in a form, by its field', (name, type) => { const form = new FormData(); form.append('contentType', type); form.append('', new Blob(['abc'], { type: 'text/plain' }), 'x'); return fetch(`${at}/object/${b}/${name}`, { method: 'POST', headers: S, body: form }) })
  await each('in pieces', async (name, type) => {
    const meta = Object.entries({ bucketName: b, objectName: name, contentType: type }).map(([key, value]) => `${key} ${Buffer.from(value).toString('base64')}`).join(','), begun = await fetch(`${at}/upload/resumable`, { method: 'POST', headers: { authorization: `Bearer ${side.said.SERVICE_ROLE_KEY}`, 'tus-resumable': '1.0.0', 'upload-length': '3', 'upload-metadata': meta } })
    if (begun.status !== 201) return begun
    const place = new URL(begun.headers.get('location')), ended = await fetch(`${side.base}${place.pathname.replace(/^(\/storage\/v1)?/, '/storage/v1')}`, { method: 'PATCH', headers: { authorization: `Bearer ${side.said.SERVICE_ROLE_KEY}`, 'tus-resumable': '1.0.0', 'upload-offset': '0', 'content-type': 'application/offset+octet-stream' }, body: 'abc' })
    return { status: ended.status, text: () => ended.text() }
  })
  await each('by a link', async (name, type) => { const made = await side.ask(null, 'POST', `/storage/v1/object/upload/sign/${b}/${name}`, { as: 'service', body: {} }); return fetch(`${at}${made.json.url}`, { method: 'PUT', headers: { 'content-type': type }, body: new Uint8Array([97, 98, 99]) }) })
  // The requests whose body is JSON.
  for (const [what, method, path, body] of [['a list', 'POST', `/object/list/${b}`, '{"prefix":"","limit":1}'], ['a bucket', 'PUT', `/bucket/${b}`, '{"public":true}'], ['a removal', 'DELETE', `/object/${b}`, '{"prefixes":["none"]}'], ['a read', 'GET', `/bucket/${b}`], ['a removal without a body', 'DELETE', `/bucket/none-${side.run}`]]) for (const type of TYPES) {
    const got = await fetch(`${at}${path}`, { method, headers: { ...S, 'content-type': type }, ...(body ? { body: Buffer.from(body) } : {}) }).catch((error) => ({ status: `not sent : ${error.cause?.code ?? error.message}`, text: async () => '' })), said = await got.text()
    let answer; try { answer = JSON.parse(said) } catch { answer = said }
    side.note(`${NONE.includes(type) ? 'no type, ' : type === 'application/json' || !body ? '' : 'JSON of another type, '}${what}, its body is ${type.length > 80 ? 'a long one' : JSON.stringify(type)}`, { status: got.status, ...(got.status < 300 ? {} : { said: answer }) })
  }
  const s3 = new S3(`${at}/s3`, { access: side.said.S3_PROTOCOL_ACCESS_KEY_ID, secret: side.said.S3_PROTOCOL_ACCESS_KEY_SECRET })
  await each('by S3', async (name, type) => { const { url, headers, body } = s3.request('PUT', `/${b}/${name}`, { body: 'abc', headers: { 'content-type': type } }); const got = await fetch(url, { method: 'PUT', headers, body }); return { status: got.status, text: async () => /<Code>(.*?)<\/Code>/.exec(await got.text())?.[1] ?? '' } })
}
