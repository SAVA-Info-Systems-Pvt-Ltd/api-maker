// A client of S3 (Signature Version 4), as small as the stories need one : it signs a request in its header, in its address, and part
// by part (`aws-chunked`).
import { createHash, createHmac } from 'node:crypto'

const hash = (bytes) => createHash('sha256').update(bytes).digest('hex'), mac = (key, text) => createHmac('sha256', key).update(text).digest()
const escaped = (text) => encodeURIComponent(text).replace(/[!'()*]/g, (letter) => `%${letter.charCodeAt(0).toString(16).toUpperCase()}`)
const EMPTY = hash(''), stamp = (time) => time.toISOString().replace(/[-:]|\.\d+/g, '')

export class S3 {
  /** `keys` : `{ access, secret, token }`. */
  constructor(base, keys, region = 'local') { Object.assign(this, { base, keys, region, host: new URL(base).host, root: new URL(base).pathname }) }

  key(day) { return mac(mac(mac(mac(`AWS4${this.keys.secret}`, day), this.region), 's3'), 'aws4_request') }

  /** The canonical text of a request, signed. */
  signature(method, path, query, headers, payload, time) {
    const names = Object.keys(headers).sort(), day = time.slice(0, 8), scope = `${day}/${this.region}/s3/aws4_request`
    const pairs = [...query].map(([name, value]) => `${escaped(name)}=${escaped(value)}`).sort().join('&')
    const canonical = [method, `${this.root}${path}`, pairs, ...names.map((name) => `${name}:${String(headers[name]).trim().replace(/ +/g, ' ')}`), '', names.join(';'), payload].join('\n')
    return { scope, names: names.join(';'), signature: mac(this.key(day), ['AWS4-HMAC-SHA256', time, scope, hash(canonical)].join('\n')).toString('hex') }
  }

  /** A signed request : `{ url, headers, body }`. `sign` : `whole` (the hash of the body), `unsigned`, `chunks`, `trailer`. */
  request(method, path, { query = {}, headers = {}, body = '', sign = 'whole', at = new Date(), wrong = false } = {}) {
    const time = stamp(at), bytes = Buffer.from(body), pairs = new URLSearchParams(query), url = `${this.base}${path}${pairs.size ? `?${[...pairs].map(([name, value]) => `${escaped(name)}=${escaped(value)}`).join('&')}` : ''}`
    const payload = { whole: hash(bytes), unsigned: 'UNSIGNED-PAYLOAD', chunks: 'STREAMING-AWS4-HMAC-SHA256-PAYLOAD', trailer: 'STREAMING-UNSIGNED-PAYLOAD-TRAILER' }[sign]
    const all = { host: this.host, 'x-amz-date': time, 'x-amz-content-sha256': payload, ...(this.keys.token ? { 'x-amz-security-token': this.keys.token } : {}), ...headers }
    const parts = []
    if (sign === 'chunks' || sign === 'trailer') Object.assign(all, { 'content-encoding': 'aws-chunked', 'x-amz-decoded-content-length': bytes.length })
    if (sign === 'trailer') all['x-amz-trailer'] = 'x-amz-checksum-crc32'
    const { scope, names, signature } = this.signature(method, path, pairs, all, payload, time)
    if (sign === 'trailer') parts.push(`${bytes.length.toString(16)}\r\n`, bytes, `\r\n0\r\nx-amz-checksum-crc32:${headers['x-checksum'] ?? crc32(bytes)}\r\n\r\n`)
    if (sign === 'chunks') {
      let last = signature
      for (const chunk of [bytes, Buffer.alloc(0)]) {
        last = mac(this.key(time.slice(0, 8)), ['AWS4-HMAC-SHA256-PAYLOAD', time, scope, last, EMPTY, hash(chunk)].join('\n')).toString('hex')
        parts.push(`${chunk.length.toString(16)};chunk-signature=${wrong ? last.replace(/^./, (letter) => (letter === '0' ? '1' : '0')) : last}\r\n`, chunk, '\r\n')
      }
    }
    const { host, ...sent } = all
    return { url, method, headers: { ...sent, authorization: `AWS4-HMAC-SHA256 Credential=${this.keys.access}/${scope}, SignedHeaders=${names}, Signature=${signature}` }, body: parts.length ? Buffer.concat(parts.map((part) => Buffer.from(part))) : bytes.length ? bytes : undefined }
  }

  /** An address which signs itself. */
  link(method, path, { expires = 60, query = {}, at = new Date() } = {}) {
    const time = stamp(at), day = time.slice(0, 8), pairs = new URLSearchParams({ ...query, 'X-Amz-Algorithm': 'AWS4-HMAC-SHA256', 'X-Amz-Credential': `${this.keys.access}/${day}/${this.region}/s3/aws4_request`, 'X-Amz-Date': time, 'X-Amz-Expires': expires, 'X-Amz-SignedHeaders': 'host', ...(this.keys.token ? { 'X-Amz-Security-Token': this.keys.token } : {}) })
    const { signature } = this.signature(method, path, pairs, { host: this.host }, 'UNSIGNED-PAYLOAD', time)
    return `${this.base}${path}?${[...pairs].map(([name, value]) => `${escaped(name)}=${escaped(value)}`).join('&')}&X-Amz-Signature=${signature}`
  }
}

/** The checksum newer SDKs send, in Base64. */
export function crc32(bytes) {
  let sum = 0xffffffff
  for (const byte of bytes) { sum ^= byte; for (let bit = 0; bit < 8; bit++) sum = sum & 1 ? (sum >>> 1) ^ 0xedb88320 : sum >>> 1 }
  const out = Buffer.alloc(4); out.writeUInt32BE((sum ^ 0xffffffff) >>> 0); return out.toString('base64')
}
