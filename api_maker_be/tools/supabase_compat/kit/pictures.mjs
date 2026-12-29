// Pictures of the stories : four fields of one color each (red, green ; blue, yellow), so that what a transformation did to one can be told
// from the colors of its corners.
import { crc32, deflateSync, inflateSync } from 'node:zlib'

const COLORS = { red: [255, 0, 0], green: [0, 255, 0], blue: [0, 0, 255], yellow: [255, 255, 0], white: [255, 255, 255], black: [0, 0, 0] }
const chunk = (type, data) => { const body = Buffer.concat([Buffer.from(type), data]), out = Buffer.alloc(data.length + 12); out.writeUInt32BE(data.length); body.copy(out, 4); out.writeUInt32BE(crc32(body), data.length + 8); return out }

/** A PNG of a size, with a see-through border of some pixels when asked. */
export function png(width = 64, height = 48, clear = 0) {
  const rows = []
  for (let y = 0; y < height; y++) {
    const row = [0]
    for (let x = 0; x < width; x++) { const out = x < clear || y < clear || x >= width - clear || y >= height - clear; row.push(...COLORS[y < height / 2 ? (x < width / 2 ? 'red' : 'green') : x < width / 2 ? 'blue' : 'yellow'], ...(clear ? [out ? 0 : 255] : [])) }
    rows.push(Buffer.from(row))
  }
  const head = Buffer.alloc(13); head.writeUInt32BE(width); head.writeUInt32BE(height, 4); head.set([8, clear ? 6 : 2, 0, 0, 0], 8)
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', head), chunk('IDAT', deflateSync(Buffer.concat(rows))), chunk('IEND', Buffer.alloc(0))])
}

/** The same picture, 64 by 48, as other programs write it. */
export const jpeg = Buffer.from('/9j/4AAQSkZJRgABAQAASABIAAD/4QBMRXhpZgAATU0AKgAAAAgAAYdpAAQAAAABAAAAGgAAAAAAA6ABAAMAAAABAAEAAKACAAQAAAABAAAAQKADAAQAAAABAAAAMAAAAAD/7QA4UGhvdG9zaG9wIDMuMAA4QklNBAQAAAAAAAA4QklNBCUAAAAAABDUHYzZjwCyBOmACZjs+EJ+/8AAEQgAMABAAwEiAAIRAQMRAf/EAB8AAAEFAQEBAQEBAAAAAAAAAAABAgMEBQYHCAkKC//EALUQAAIBAwMCBAMFBQQEAAABfQECAwAEEQUSITFBBhNRYQcicRQygZGhCCNCscEVUtHwJDNicoIJChYXGBkaJSYnKCkqNDU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6g4SFhoeIiYqSk5SVlpeYmZqio6Slpqeoqaqys7S1tre4ubrCw8TFxsfIycrS09TV1tfY2drh4uPk5ebn6Onq8fLz9PX29/j5+v/EAB8BAAMBAQEBAQEBAQEAAAAAAAABAgMEBQYHCAkKC//EALURAAIBAgQEAwQHBQQEAAECdwABAgMRBAUhMQYSQVEHYXETIjKBCBRCkaGxwQkjM1LwFWJy0QoWJDThJfEXGBkaJicoKSo1Njc4OTpDREVGR0hJSlNUVVZXWFlaY2RlZmdoaWpzdHV2d3h5eoKDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uLj5OXm5+jp6vLz9PX29/j5+v/bAEMAAgICAgICAwICAwQDAwMEBQQEBAQFBwUFBQUFBwgHBwcHBwcICAgICAgICAoKCgoKCgsLCwsLDQ0NDQ0NDQ0NDf/bAEMBAgICAwMDBgMDBg0JBwkNDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDQ0NDf/dAAQABP/aAAwDAQACEQMRAD8A+L6KKK/lM/38CiiigD9KKKKK/ls/4VwooooA/9D4vor5Dor+qP8AimX/ANVJ/wCWn/3yf2p/xUM/6kH/AJdf/e59eUV8h0Uf8Uy/+qk/8tP/AL5D/ioZ/wBSD/y6/wDvc/eSiv0wor/mx/4id/1Df+T/AP2p/j//AMSL/wDU7/8ALf8A+7n5n0V+mFFH/ETv+ob/AMn/APtQ/wCJF/8Aqd/+W/8A93P/0fxzooor/fw/KwooooA/sUooor/gHP6oCiiigD//2Q==', 'base64')
export const gif = Buffer.from('R0lGODdhQAAwAKIAAAAAAAAA//8AAAD/AP//AP///wAAAAAAACH5BAQAAAAALAAAAABAADAAAAPEKLrc/mzISau9FOrdsP8VJ2pg6Y1oZ65Z6rLw4L7xOqe1fY+5ufM90E8UFA43xc8RmcQsSc3LExKVTh1VyxWbbW0XXe9XEJ6MwWXZmZxes8vutPosj6cD+Lx+z+/rCYCBgoOEhYJ+iIl7hoyNg4qQiI6TjJGWi5SZh5ecmp4EnJ2fmaGXo6SlkaeUqaqrjq2Qr7CxibONtba3hrmSu4W9fr/AwXzDhMXGx5vJecvMzQHPgdHO06DV0tfZ2tPc19jV4N/XCQA7', 'base64')
export const svg = Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48"><rect width="32" height="24" fill="#f00"/><rect x="32" width="32" height="24" fill="#0f0"/><rect y="24" width="32" height="24" fill="#00f"/><rect x="32" y="24" width="32" height="24" fill="#ff0"/></svg>')

/** A GIF of three frames : the picture, its fields in another order each time. */
export const moving = (() => {
  const [width, height] = [64, 48], colors = ['red', 'green', 'blue', 'yellow', 'white', 'black', 'black', 'black'], u16 = (number) => [number & 255, number >> 8]
  // The pixels as codes of 4 bits. The table of codes is emptied (code 8) before it grows : nothing is made smaller, and nothing has to be looked up.
  const frame = (turn) => {
    const codes = []
    for (let at = 0; at < width * height; at++) { if (at % 5 === 0) codes.push(8); const x = at % width, y = Math.floor(at / width); codes.push(((y < height / 2 ? 0 : 2) + (x < width / 2 ? 0 : 1) + turn) % 4) }
    codes.push(9); if (codes.length % 2) codes.push(0)
    const data = Buffer.from(Array.from({ length: codes.length / 2 }, (_, at) => codes[at * 2] | (codes[at * 2 + 1] << 4))), blocks = []
    for (let at = 0; at < data.length; at += 255) { const block = data.subarray(at, at + 255); blocks.push(Buffer.from([block.length]), block) }
    return Buffer.concat([Buffer.from([0x21, 0xf9, 4, 0, ...u16(10), 0, 0, 0x2c, 0, 0, 0, 0, ...u16(width), ...u16(height), 0, 3]), ...blocks, Buffer.from([0])])
  }
  return Buffer.concat([Buffer.from('GIF89a'), Buffer.from([...u16(width), ...u16(height), 0xf2, 0, 0, ...colors.flatMap((name) => COLORS[name])]), Buffer.from('21ff0b4e45545343415045322e300301000000', 'hex'), frame(0), frame(1), frame(2), Buffer.from([0x3b])])
})()
/** An SVG which runs a script when it is opened, in every way it can. */
export const running = Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="64" height="48" onload="alert(1)"><script>alert(2)</script><a xlink:href="javascript:alert(3)"><rect width="32" height="24" fill="#f00" onclick="alert(4)"/></a><a href="https://example.com"><text>x</text></a></svg>')
/** The head of files which hold pictures in another format. */
export const others = { 'p.heic': Buffer.from('00000018667479706865696300000000686569636d696631', 'hex'), 'p.tiff': Buffer.from('49492a0008000000', 'hex'), 'p.ico': Buffer.from('000001000100101000000100200068040000160000', 'hex'), 'p.pdf': Buffer.from('%PDF-1.4\n') }

/** A JPEG as a camera held upright writes it : the pixels lie, and a note says how to turn them (EXIF, 6 : a quarter to the right). */
export const turned = (() => {
  const tiff = Buffer.from('4d4d002a00000008000101120003000000010006000000000000', 'hex'), body = Buffer.concat([Buffer.from('Exif\0\0', 'latin1'), tiff]), size = Buffer.alloc(2); size.writeUInt16BE(body.length + 2)
  // (The picture has an EXIF already, behind its JFIF : this one takes its place.)
  const begins = 20, ends = begins + 2 + jpeg.readUInt16BE(begins + 2)
  return Buffer.concat([jpeg.subarray(0, begins), Buffer.from([0xff, 0xe1]), size, body, jpeg.subarray(ends)])
})()

/** The pixels of a PNG with 8 bits a color. */
function pixels(bytes) {
  let at = 8, data = [], head, palette, clear
  while (at < bytes.length) { const size = bytes.readUInt32BE(at), type = bytes.toString('latin1', at + 4, at + 8), body = bytes.subarray(at + 8, at + 8 + size); if (type === 'IHDR') head = body; if (type === 'PLTE') palette = body; if (type === 'tRNS') clear = body; if (type === 'IDAT') data.push(body); at += size + 12 }
  const width = head.readUInt32BE(0), height = head.readUInt32BE(4), depth = head[8], kind = head[9], parts = { 0: 1, 2: 3, 3: 1, 4: 2, 6: 4 }[kind], raw = inflateSync(Buffer.concat(data)), wide = Math.ceil((width * parts * depth) / 8), step = Math.max(1, (parts * depth) >> 3), rows = []
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (wide + 1)], row = Buffer.from(raw.subarray(y * (wide + 1) + 1, (y + 1) * (wide + 1))), up = rows[y - 1]
    for (let x = 0; x < wide; x++) { const a = x >= step ? row[x - step] : 0, b = up?.[x] ?? 0, c = x >= step ? up?.[x - step] ?? 0 : 0, p = a + b - c, near = Math.abs(p - a) <= Math.abs(p - b) && Math.abs(p - a) <= Math.abs(p - c) ? a : Math.abs(p - b) <= Math.abs(p - c) ? b : c; row[x] = (row[x] + [0, a, b, (a + b) >> 1, near][filter]) & 255 }
    rows.push(row)
  }
  return { width, height, at: (x, y) => {
    if (kind === 3) { const place = (rows[y][(x * depth) >> 3] >> (8 - depth - ((x * depth) % 8))) & ((1 << depth) - 1); return [...palette.subarray(place * 3, place * 3 + 3), clear?.[place] ?? 255] }
    const one = [...rows[y].subarray(x * step, x * step + step)]; return kind === 2 ? [...one, 255] : kind === 6 ? one : [one[0], one[0], one[0], one[1] ?? 255]
  } }
}

const colorOf = ([r, g, b, a]) => (a < 128 ? 'clear' : Object.entries(COLORS).map(([name, [x, y, z]]) => [Math.abs(r - x) + Math.abs(g - y) + Math.abs(b - z), name]).sort((one, two) => one[0] - two[0])[0][1])

/** How many frames a GIF has. */
function framesOfGif(bytes) {
  const table = (flags) => (flags & 0x80 ? 3 << ((flags & 7) + 1) : 0), past = (at) => { while (bytes[at]) at += bytes[at] + 1; return at + 1 }
  let at = 13 + table(bytes[10]), frames = 0
  while (bytes[at] === 0x21 || bytes[at] === 0x2c) { if (bytes[at] === 0x21) at = past(at + 2); else { frames++; at = past(at + 11 + table(bytes[at + 9])) } }
  return frames
}
/** How many frames a WebP has. */
function framesOfWebp(bytes) { let frames = 0; for (let at = 12; at + 8 <= bytes.length; at += 8 + bytes.readUInt32LE(at + 4) + (bytes.readUInt32LE(at + 4) & 1)) if (bytes.toString('latin1', at, at + 4) === 'ANMF') frames++; return frames }

/** What a picture is : its format, its size, how many frames it has when it moves, and for a PNG the colors near its corners (a picture of a few
 * pixels has one color, by the way it was made smaller). */
export function seen(bytes) {
  const text = bytes.toString('latin1', 0, 16), moves = (frames) => (frames > 1 ? `, ${frames} frames` : '')
  if (text.startsWith('\x89PNG')) { const { width, height, at } = pixels(bytes), near = (x, y) => width < 4 || height < 4 ? '' : colorOf(at(Math.min(width - 1, Math.max(0, x)), Math.min(height - 1, Math.max(0, y)))); return `png ${width}x${height} ${[near(1, 1), near(width - 2, 1), near(1, height - 2), near(width - 2, height - 2)].join(' ')}`.trim() }
  if (text.startsWith('GIF8')) return `gif ${bytes.readUInt16LE(6)}x${bytes.readUInt16LE(8)}${moves(framesOfGif(bytes))}`
  if (text.startsWith('RIFF') && text.slice(8, 12) === 'WEBP') { const kind = bytes.toString('latin1', 12, 16); if (kind === 'VP8X') return `webp ${1 + bytes.readUIntLE(24, 3)}x${1 + bytes.readUIntLE(27, 3)}${moves(framesOfWebp(bytes))}`; if (kind === 'VP8L') { const bits = bytes.readUInt32LE(21); return `webp ${1 + (bits & 0x3fff)}x${1 + ((bits >> 14) & 0x3fff)}` } return `webp ${bytes.readUInt16LE(26) & 0x3fff}x${bytes.readUInt16LE(28) & 0x3fff}` }
  if (text.slice(4, 8) === 'ftyp') { const at = bytes.indexOf('ispe', 0, 'latin1'); return `avif ${bytes.readUInt32BE(at + 8)}x${bytes.readUInt32BE(at + 12)}` }
  if (bytes[0] === 0xff && bytes[1] === 0xd8) { for (let at = 2; at < bytes.length; at += 2 + bytes.readUInt16BE(at + 2)) if (bytes[at] === 0xff && bytes[at + 1] >= 0xc0 && bytes[at + 1] <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(bytes[at + 1])) return `jpeg ${bytes.readUInt16BE(at + 7)}x${bytes.readUInt16BE(at + 5)}` }
  return null
}
