// Pictures which Storage makes smaller (`/render/image`) : sizes, ways to fit, where they are cut, formats, what a browser keeps of them,
// signed links, and files which are no pictures. The bytes are each program's own : format, size and colors are compared.
import { gif, jpeg, moving, others, png, running, seen, svg, turned } from '../kit/pictures.mjs'
import { Auth } from '../kit/people.mjs'

const KEEP = ['content-type', 'cache-control', 'x-transformations', 'vary', 'x-robots-tag', 'content-disposition', 'accept-ranges']

export default async function images(side) {
  const b = `img${side.run}`, S = { apikey: side.service }
  /** Asks for a picture ; `tag` : a new name of its bytes is there. */
  const ask = async (step, path, headers = {}, method = 'GET') => {
    const got = await fetch(`${side.base}/storage/v1${path}`, { method, headers }), bytes = Buffer.from(await got.arrayBuffer()), said = seen(bytes)
    const text = () => { const text = bytes.toString('utf8'); try { return JSON.parse(text) } catch { return text.slice(0, 200) } }
    if (step) side.note(step, { status: got.status, body: bytes.length ? said ?? text() : '', ...Object.fromEntries(KEEP.filter((name) => got.headers.get(name) !== null).map((name) => [name, got.headers.get(name)])), tag: /^W\/"/.test(got.headers.get('etag') ?? '') ? 'weak' : got.headers.has('etag'), changed: got.headers.has('last-modified'), length: got.headers.get('content-length') === null ? null : Number(got.headers.get('content-length')) === bytes.length || method === 'HEAD' })
    return got
  }
  await side.ask(null, 'POST', '/storage/v1/bucket', { as: 'service', body: { name: b, public: true } }); await side.ask(null, 'POST', '/storage/v1/bucket', { as: 'service', body: { name: `${b}-own`, public: false } })
  const put = (name, body, type, bucket = b, more = {}) => side.ask(null, 'POST', `/storage/v1/object/${bucket}/${name}`, { as: 'service', body: new Uint8Array(body), headers: { 'content-type': type, 'cache-control': 'max-age=60', ...more } })
  await put('p.png', png(), 'image/png'); await put('clear.png', png(64, 48, 8), 'image/png'); await put('p.jpg', jpeg, 'image/jpeg'); await put('turned.jpg', turned, 'image/jpeg'); await put('p.gif', gif, 'image/gif'); await put('p.svg', svg, 'image/svg+xml'); await put('no.png', Buffer.from('no picture'), 'image/png'); await put('a.txt', Buffer.from('one'), 'text/plain'); await put('empty.png', Buffer.alloc(0), 'image/png'); await put('cut.png', png().subarray(0, 90), 'image/png'); await put('own.png', png(), 'image/png', `${b}-own`)
  await put('moving.gif', moving, 'image/gif'); await put('running.svg', running, 'image/svg+xml'); await put('packed.png', png(), 'image/png', b, { 'content-encoding': 'gzip' }); await put('still.png', png(), 'image/png', `${b}-own`, { 'cache-control': 'no-transform, max-age=5' }); await put('hidden.png', png(), 'image/png', b, { 'x-robots-tag': 'noindex' }); for (const [name, bytes] of Object.entries(others)) await put(name, bytes, 'application/octet-stream')
  const at = (query, name = 'p.png') => `/render/image/public/${b}/${name}${query ? `?${query}` : ''}`

  // ───────────── sizes, and how a picture fits into them
  for (const query of ['', 'width=32', 'height=24', 'width=32&height=32', 'width=200', 'width=200&height=100', 'width=0', 'width=0&height=0', 'width=32&height=0', 'width=1', 'width=1&height=1', 'width=20&height=48', 'width=2500', 'width=5000&height=10', 'width=33&height=17']) for (const resize of ['', 'cover', 'contain', 'fill']) await ask(`${query || 'nothing'}${resize ? `, ${resize}` : ''}`, at([query, resize && `resize=${resize}`].filter(Boolean).join('&')))
  // ───────────── where it is cut
  for (const gravity of ['no', 'so', 'ea', 'we', 'noea', 'nowe', 'soea', 'sowe', 'ce']) for (const size of ['width=16&height=48', 'width=48&height=10', 'width=20&height=20']) await ask(`gravity ${gravity}, ${size}`, at(`${size}&gravity=${gravity}`))
  for (const more of ['gravity=nowe&x_offset=16&y_offset=0', 'gravity=we&x_offset=0.5', 'gravity=ea&x_offset=8&y_offset=-4', 'gravity=no&y_offset=0.25', 'gravity=ce&x_offset=-10', 'gravity=fp&x_offset=0&y_offset=0', 'gravity=fp&x_offset=1&y_offset=1', 'gravity=fp&x_offset=0.5&y_offset=0.5', 'gravity=fp', 'gravity=fp&x_offset=0.5', 'gravity=fp&x_offset=2&y_offset=0', 'x_offset=5', 'gravity=nowe&resize=contain', 'gravity=nowe&resize=fill']) for (const size of ['width=16&height=48', 'width=64&height=12']) await ask(`cut ${more}, ${size}`, at(`${size}&${more}`))
  // ───────────── formats, qualities, and what a browser takes
  const browser = { accept: 'image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8' }
  for (const [name, headers] of [['nobody', {}], ['a browser', browser], ['a browser without avif', { accept: 'image/webp,*/*' }], ['an old browser', { accept: 'image/png,image/*;q=0.8' }]]) for (const file of ['p.png', 'p.jpg', 'p.gif', 'clear.png']) for (const query of ['width=32', 'width=32&format=origin']) await ask(`${file} for ${name}, ${query}`, at(query, file), headers)
  for (const query of ['format=webp', 'format=webp&width=20', 'format=avif&width=32', 'format=png', 'format=', 'quality=20', 'quality=100', 'quality=19', 'quality=101', 'quality=x', 'quality=50.5', 'width=x', 'width=-1', 'width=1.5', 'width=', 'height=1e1', 'width=32&width=16', 'resize=', 'resize=none', 'resize=COVER', 'gravity=x', 'gravity=no&x_offset=x', 'nope=1', 'width=99999999999999999999']) await ask(`asked with ${query}`, at(query, 'p.jpg'))
  await ask('a picture which was turned', at('format=origin', 'turned.jpg')); await ask('a picture which was turned, smaller', at('width=24', 'turned.jpg')); await ask('see-through, cut', at('width=20&height=20', 'clear.png')); await ask('see-through, whole', at('width=32', 'clear.png'))
  // ───────────── pictures which move, and WebP as the file : one each side made itself
  for (const [name, from] of [['p.webp', 'p.jpg'], ['clear.webp', 'clear.png'], ['moving.webp', 'moving.gif']]) await put(name, Buffer.from(await (await fetch(`${side.base}/storage/v1${at('format=webp', from)}`)).arrayBuffer()), 'image/webp')
  for (const file of ['moving.gif', 'p.webp', 'clear.webp', 'moving.webp']) for (const [name, headers] of [['nobody', {}], ['a browser', browser]]) for (const query of ['', 'width=32', 'width=20&height=20', 'width=32&format=origin', 'width=32&format=webp']) await ask(`${file} for ${name}, ${query || 'as it is'}`, at(query, file), headers)
  for (const file of ['running.svg', 'p.svg']) for (const query of ['', 'width=10', 'format=webp']) await ask(`${file}, ${query || 'as it is'}, for a browser`, at(query, file), browser)
  await ask('a packed picture', at('width=10', 'packed.png')); await ask('a picture which says what robots do', at('width=10', 'hidden.png'))
  for (const name of Object.keys(others)) await ask(`${name}, width=10`, at('width=10', name))
  // ───────────── what is no picture
  for (const file of ['no.png', 'a.txt', 'empty.png', 'cut.png', 'none.png', 'p.svg']) for (const query of ['width=10', '']) await ask(`${file}, ${query || 'as it is'}`, at(query, file))
  // ───────────── what is kept
  const first = await ask(null, at('width=32')), tag = first.headers.get('etag') ?? '"x"', later = new Date(Date.now() + 60000).toUTCString(), long = new Date(0).toUTCString()
  for (const [step, headers] of [['the same tag', { 'if-none-match': tag }], ['another tag', { 'if-none-match': '"x"' }], ['any tag', { 'if-none-match': '*' }], ['if it is that tag', { 'if-match': tag }], ['if it is any', { 'if-match': '*' }], ['if it is another', { 'if-match': '"x"' }], ['changed since long ago', { 'if-modified-since': long }], ['changed since now', { 'if-modified-since': later }], ['not changed since long ago', { 'if-unmodified-since': long }], ['not changed since now', { 'if-unmodified-since': later }], ['a part', { range: 'bytes=0-9' }], ['the tag for a browser', { ...browser, 'if-none-match': tag }]]) await ask(`kept : ${step}`, at('width=32'), headers)
  const other = await ask(null, at('width=33')); side.note('another size has another tag', other.headers.get('etag') !== tag)
  await ask('saved under a name', at('width=32&download=x.png')); await ask('saved', at('width=32&download')); await ask('its head', at('width=32'), {}, 'HEAD'); await ask('a post', at('width=32'), {}, 'POST')
  // ───────────── who may
  const auth = new Auth(side), token = (await auth.person?.('pic'))?.access_token
  for (const [step, path, headers] of [['a private file as a public one', `/render/image/public/${b}-own/own.png?width=10`, {}], ['a private file, nobody', `/render/image/authenticated/${b}-own/own.png?width=10`, {}], ['a private file, anon', `/render/image/authenticated/${b}-own/own.png?width=10`, { apikey: side.anon }], ['a private file, the server', `/render/image/authenticated/${b}-own/own.png?width=10`, S], ['a public file, the server', `/render/image/authenticated/${b}/p.png?width=10`, S], ['no name', `/render/image/public/${b}/?width=10`, {}]]) await ask(step, path, headers)
  // (No bucket : Storage says that the bucket or that the file is not there, whichever it finds out first.)
  const nowhere = await (await fetch(`${side.base}/storage/v1/render/image/public/none/p.png?width=10`)).json(); side.note('no bucket', [nowhere.statusCode, /^(Bucket|Object) not found$/.test(nowhere.message)])
  // ───────────── signed links
  const sign = async (step, transform, name = 'own.png') => {
    const made = await side.ask(null, 'POST', `/storage/v1/object/sign/${b}-own/${name}`, { as: 'service', body: { expiresIn: 600, ...(transform === undefined ? {} : { transform }) } }), url = made.json?.signedURL
    const claims = url ? JSON.parse(Buffer.from(new URL(url, side.base).searchParams.get('token').split('.')[1], 'base64url')) : null
    side.note(`${step} : the link`, { status: made.status, said: url ? { path: url.split('?')[0], transformations: claims.transformations } : made.json }); return url
  }
  for (const [step, transform] of [['no transformation', undefined], ['a size', { width: 20, height: 10 }], ['every option', { width: 20, height: 20, resize: 'fill', quality: 50, format: 'origin' }], ['where it is cut', { width: 10, height: 40, gravity: 'nowe', x_offset: 5, y_offset: 1 }], ['a point', { width: 10, height: 10, gravity: 'fp', x_offset: 0.1, y_offset: 0.9 }], ['nothing in it', {}], ['a wrong size', { width: 'x' }], ['a wrong way', { resize: 'x' }], ['a wrong quality', { quality: 5 }], ['no object', 'x'], ['null', null], ['more than there is', { width: 10, more: 1 }]]) {
    const url = await sign(step, transform); if (url) { await ask(`${step} : the picture`, url); await ask(`${step} : with another size`, `${url}&width=5&height=5`) }
  }
  const still = await sign('a file nobody may change', { width: 10 }, 'still.png'); if (still) await ask('a file nobody may change : the picture', still)
  const plain = await sign('a file nobody may change, as it is', undefined, 'still.png'); if (plain) await ask('a file nobody may change, as it is : the file', plain)
  await ask('a link of nobody', `/render/image/sign/${b}-own/own.png?token=x`); await ask('a link without its token', `/render/image/sign/${b}-own/own.png`)
}
