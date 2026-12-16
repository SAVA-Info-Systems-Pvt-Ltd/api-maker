// Small PNG files made in memory, and the size read back from one (image transformations).
import { randomBytes } from 'node:crypto'
import { deflateSync } from 'node:zlib'

const CRC_TABLE = (() => {
    const table = new Uint32Array(256)
    for (let n = 0; n < 256; n++) {
        let c = n
        for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1
        table[n] = c >>> 0
    }
    return table
})()

function crc32(bytes: Buffer): number {
    let c = 0xffffffff
    for (const byte of bytes) c = CRC_TABLE[(c ^ byte) & 0xff] ^ (c >>> 8)
    return (c ^ 0xffffffff) >>> 0
}

function chunk(type: string, data: Buffer): Buffer {
    const length = Buffer.alloc(4)
    length.writeUInt32BE(data.length)
    const body = Buffer.concat([Buffer.from(type, 'ascii'), data])
    const crc = Buffer.alloc(4)
    crc.writeUInt32BE(crc32(body))
    return Buffer.concat([length, body, crc])
}

/** An RGB PNG of one colour, or of random pixels (`noise`, which compresses badly : a big file). */
export function png(width: number, height: number, noise = false): Uint8Array {
    const header = Buffer.alloc(13)
    header.writeUInt32BE(width, 0)
    header.writeUInt32BE(height, 4)
    header[8] = 8 // bits per sample
    header[9] = 2 // RGB
    const rows: Buffer[] = []
    for (let y = 0; y < height; y++) {
        const row = noise ? randomBytes(1 + width * 3) : Buffer.alloc(1 + width * 3)
        row[0] = 0 // no filter
        if (!noise) {
            for (let x = 0; x < width; x++) {
                row[1 + x * 3] = 12
                row[2 + x * 3] = 83
                row[3 + x * 3] = 164
            }
        }
        rows.push(row)
    }
    const signature = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])
    return new Uint8Array(
        Buffer.concat([
            signature,
            chunk('IHDR', header),
            chunk('IDAT', deflateSync(Buffer.concat(rows))),
            chunk('IEND', Buffer.alloc(0)),
        ]),
    )
}

/** Width and height of a PNG, null when the bytes are no PNG. */
export function pngSize(bytes: Uint8Array): { width: number; height: number } | null {
    const b = Buffer.from(bytes)
    if (b.length < 24 || b.readUInt32BE(0) !== 0x89504e47) return null
    return { width: b.readUInt32BE(16), height: b.readUInt32BE(20) }
}
