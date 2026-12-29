// An authenticator of WebAuthn : it makes a credential of P-256 and signs with it, as a phone or a security key does.
import { createHash, generateKeyPairSync, randomBytes, sign } from 'node:crypto'

const written = (bytes) => Buffer.from(bytes).toString('base64url')
const hash = (bytes) => createHash('sha256').update(bytes).digest()
const head = (major, count) => (count < 24 ? Buffer.from([(major << 5) | count]) : count < 256 ? Buffer.from([(major << 5) | 24, count]) : Buffer.from([(major << 5) | 25, count >> 8, count & 255]))
/** A value in CBOR : numbers, texts, bytes and maps. */
const cbor = (value) => {
  if (typeof value === 'number') return value >= 0 ? head(0, value) : head(1, -1 - value)
  if (typeof value === 'string') return Buffer.concat([head(3, Buffer.byteLength(value)), Buffer.from(value)])
  if (Buffer.isBuffer(value)) return Buffer.concat([head(2, value.length), value])
  return Buffer.concat([head(5, value.size), ...[...value].flatMap(([key, one]) => [cbor(key), cbor(one)])])
}

export class Authenticator {
  constructor({ aaguid = Buffer.alloc(16), synced = true, verifies = true } = {}) {
    Object.assign(this, { aaguid, synced, verifies, count: 0, id: randomBytes(16) })
    this.key = generateKeyPairSync('ec', { namedCurve: 'P-256' }).privateKey
    const { x, y } = this.key.export({ format: 'jwk' })
    this.cose = cbor(new Map([[1, 2], [3, -7], [-1, 1], [-2, Buffer.from(x, 'base64url')], [-3, Buffer.from(y, 'base64url')]]))
  }

  data(site, attested) {
    const flags = 1 | (this.verifies ? 4 : 0) | (this.synced ? 24 : 0) | (attested ? 64 : 0), count = Buffer.alloc(4)
    count.writeUInt32BE(this.count)
    const parts = [hash(site), Buffer.from([flags]), count]
    if (attested) { const length = Buffer.alloc(2); length.writeUInt16BE(this.id.length); parts.push(this.aaguid, length, this.id, this.cose) }
    return Buffer.concat(parts)
  }

  client(type, challenge, origin) { return Buffer.from(JSON.stringify({ type, challenge, origin, crossOrigin: false })) }

  answer(response) { return { id: written(this.id), rawId: written(this.id), type: 'public-key', response, clientExtensionResults: {}, authenticatorAttachment: 'platform' } }

  /** A new credential for a challenge. */
  register(challenge, { site = 'localhost', origin = 'http://localhost:3000' } = {}) {
    const object = cbor(new Map([['fmt', 'none'], ['attStmt', new Map()], ['authData', this.data(site, true)]]))
    return this.answer({ clientDataJSON: written(this.client('webauthn.create', challenge, origin)), attestationObject: written(object), transports: ['internal', 'hybrid'] })
  }

  /** A challenge signed. `still` : the counter does not go up ; `spoil` : the signature is wrong. */
  sign(challenge, { site = 'localhost', origin = 'http://localhost:3000', handle, still = false, spoil = false } = {}) {
    if (!still) this.count++
    const client = this.client('webauthn.get', challenge, origin), data = this.data(site, false)
    const signature = sign('sha256', Buffer.concat([data, hash(client)]), this.key)
    if (spoil) signature[signature.length - 1] ^= 1
    return this.answer({ clientDataJSON: written(client), authenticatorData: written(data), signature: written(signature), ...(handle ? { userHandle: written(handle) } : {}) })
  }
}
