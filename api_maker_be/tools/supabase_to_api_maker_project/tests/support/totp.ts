// The codes of an authenticator app (RFC 6238 : HMAC-SHA1, 30 seconds, 6 digits), for the MFA tests.
import { createHmac } from 'node:crypto'

const BASE32 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'

function bytesOfBase32(secret: string): Buffer {
    let bits = ''
    for (const char of secret.replace(/=+$/, '').toUpperCase()) {
        const value = BASE32.indexOf(char)
        if (value >= 0) bits += value.toString(2).padStart(5, '0')
    }
    const bytes: number[] = []
    for (let at = 0; at + 8 <= bits.length; at += 8) bytes.push(Number.parseInt(bits.slice(at, at + 8), 2))
    return Buffer.from(bytes)
}

export function totp(secret: string, now = Date.now()): string {
    const counter = Buffer.alloc(8)
    counter.writeBigUInt64BE(BigInt(Math.floor(now / 1000 / 30)))
    const hash = createHmac('sha1', bytesOfBase32(secret)).update(counter).digest()
    const offset = hash[hash.length - 1] & 0x0f
    const code = (hash.readUInt32BE(offset) & 0x7fffffff) % 1_000_000
    return code.toString().padStart(6, '0')
}
