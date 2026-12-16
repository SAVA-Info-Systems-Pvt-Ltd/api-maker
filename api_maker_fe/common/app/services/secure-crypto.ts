/**
 * The cryptography of the encrypted channel between the admin panel and the Rust backend (am-sc1) :
 * ECDH on P-256 for the key of a session, HKDF-SHA256 to derive it, AES-256-GCM for every message.
 * The backend does the same (`crates/am-crypto/src/channel.rs` of the server).
 *
 * Web Crypto does it where the browser has it. A page served over plain HTTP from another host than
 * `localhost` has no `crypto.subtle` : there the same algorithms run from the implementation below
 * (P-256 on BigInt, SHA-256, HMAC, HKDF, AES-256-GCM), which gives the same bytes.
 */

/** Bytes of the nonce in front of every sealed message. */
export const NONCE_LEN = 12;
/** Bytes of the tag at the end of every sealed message. */
export const TAG_LEN = 16;
/** Bytes of a public key of P-256, uncompressed (`0x04`, x, y). */
export const PUBLIC_KEY_LEN = 65;

const encoder = new TextEncoder();
const SESSION_INFO = encoder.encode('am-sc1 session key');

/** The key of a session : what seals and opens its messages. */
export interface ISealKey {
    /** `plain` sealed : a new random nonce, the ciphertext, its tag. */
    seal(aad: Uint8Array, plain: Uint8Array): Promise<Uint8Array>;
    /** What a sealed message holds; fails when it is not one of this key with this additional data. */
    open(aad: Uint8Array, sealed: Uint8Array): Promise<Uint8Array>;
}

/** The key pair of the browser for one session. */
export interface IKeyPair {
    /** Its public key, uncompressed. */
    publicKey: Uint8Array;
    /** The key of the session, from the public key of the server. */
    agree(serverPublicKey: Uint8Array): Promise<ISealKey>;
}

/** Whether the browser gives Web Crypto to this page. */
export function hasWebCrypto(): boolean {
    return typeof globalThis.crypto !== 'undefined' && !!globalThis.crypto.subtle && globalThis.isSecureContext !== false;
}

/** A new key pair for a session : Web Crypto where there is one, the implementation of this file otherwise. */
export async function newKeyPair(): Promise<IKeyPair> {
    return hasWebCrypto() ? webCryptoKeyPair() : fallbackKeyPair();
}

export function randomBytes(length: number): Uint8Array {
    const bytes = new Uint8Array(length);
    globalThis.crypto.getRandomValues(bytes);
    return bytes;
}

export function concat(...parts: Uint8Array[]): Uint8Array {
    const out = new Uint8Array(parts.reduce((total, part) => total + part.length, 0));
    let at = 0;
    for (const part of parts) {
        out.set(part, at);
        at += part.length;
    }
    return out;
}

/** Base64 of URLs without padding, as the backend writes it. */
export function toBase64Url(bytes: Uint8Array): string {
    let text = '';
    const step = 0x8000;
    for (let at = 0; at < bytes.length; at += step) {
        text += String.fromCharCode.apply(null, <any>bytes.subarray(at, at + step));
    }
    return btoa(text).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

export function fromBase64Url(text: string): Uint8Array {
    const plain = text.replace(/-/g, '+').replace(/_/g, '/');
    const binary = atob(plain + '==='.slice((plain.length + 3) % 4));
    const bytes = new Uint8Array(binary.length);
    for (let at = 0; at < binary.length; at++) bytes[at] = binary.charCodeAt(at);
    return bytes;
}

/** The salt of HKDF : the public key of the browser, then the one of the server. */
function saltOf(browserPublicKey: Uint8Array, serverPublicKey: Uint8Array): Uint8Array {
    return concat(browserPublicKey, serverPublicKey);
}

function checkPublicKey(key: Uint8Array) {
    if (key.length !== PUBLIC_KEY_LEN || key[0] !== 0x04) throw new Error('The public key of the server is not an uncompressed point of P-256.');
}

// ---------------------------------------------------------------------------------------------------------------
// Web Crypto
// ---------------------------------------------------------------------------------------------------------------

async function webCryptoKeyPair(): Promise<IKeyPair> {
    const subtle = globalThis.crypto.subtle;
    const pair = await subtle.generateKey({
        name: 'ECDH',
        namedCurve: 'P-256',
    }, false, ['deriveBits']);
    const publicKey = new Uint8Array(await subtle.exportKey('raw', pair.publicKey));
    return {
        publicKey,
        async agree(serverPublicKey: Uint8Array): Promise<ISealKey> {
            checkPublicKey(serverPublicKey);
            const server = await subtle.importKey('raw', serverPublicKey, {
                name: 'ECDH',
                namedCurve: 'P-256',
            }, false, []);
            const shared = await subtle.deriveBits({
                name: 'ECDH',
                public: server,
            }, pair.privateKey, 256);
            const base = await subtle.importKey('raw', shared, 'HKDF', false, ['deriveKey']);
            const key = await subtle.deriveKey(
                {
                    name: 'HKDF',
                    hash: 'SHA-256',
                    salt: saltOf(publicKey, serverPublicKey),
                    info: SESSION_INFO,
                },
                base,
                {
                    name: 'AES-GCM',
                    length: 256,
                },
                false,
                ['encrypt', 'decrypt'],
            );
            return webCryptoSealKey(key);
        },
    };
}

function webCryptoSealKey(key: CryptoKey): ISealKey {
    const subtle = globalThis.crypto.subtle;
    return {
        async seal(aad: Uint8Array, plain: Uint8Array): Promise<Uint8Array> {
            const nonce = randomBytes(NONCE_LEN);
            const sealed = await subtle.encrypt({
                name: 'AES-GCM',
                iv: nonce,
                additionalData: aad,
                tagLength: 128,
            }, key, plain);
            return concat(nonce, new Uint8Array(sealed));
        },
        async open(aad: Uint8Array, sealed: Uint8Array): Promise<Uint8Array> {
            if (sealed.length < NONCE_LEN + TAG_LEN) throw new Error('The message is too short.');
            const nonce = sealed.subarray(0, NONCE_LEN);
            const plain = await subtle.decrypt({
                name: 'AES-GCM',
                iv: nonce,
                additionalData: aad,
                tagLength: 128,
            }, key, sealed.subarray(NONCE_LEN));
            return new Uint8Array(plain);
        },
    };
}

// ---------------------------------------------------------------------------------------------------------------
// The same algorithms without Web Crypto
// ---------------------------------------------------------------------------------------------------------------

/** A key pair of the implementation of this file, whatever the browser has (exported for its checks). */
export async function fallbackKeyPair(): Promise<IKeyPair> {
    const secret = randomScalar();
    const publicKey = encodePoint(multiply(secret, G));
    return {
        publicKey,
        async agree(serverPublicKey: Uint8Array): Promise<ISealKey> {
            checkPublicKey(serverPublicKey);
            const shared = multiply(secret, decodePoint(serverPublicKey));
            const secretBytes = bigToBytes(shared.x, 32);
            const key = hkdfSha256(secretBytes, saltOf(publicKey, serverPublicKey), SESSION_INFO);
            return fallbackSealKey(key);
        },
    };
}

/** The key of a session from bytes : for the implementation of this file (exported for its checks). */
export function fallbackSealKey(keyBytes: Uint8Array): ISealKey {
    const aes = new Aes256(keyBytes);
    return {
        async seal(aad: Uint8Array, plain: Uint8Array): Promise<Uint8Array> {
            return gcmSeal(aes, randomBytes(NONCE_LEN), aad, plain);
        },
        async open(aad: Uint8Array, sealed: Uint8Array): Promise<Uint8Array> {
            return gcmOpen(aes, aad, sealed);
        },
    };
}

// ---- P-256 ----------------------------------------------------------------------------------------------------

const P = BigInt('0xffffffff00000001000000000000000000000000ffffffffffffffffffffffff');
const N = BigInt('0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551');
const B = BigInt('0x5ac635d8aa3a93e7b3ebbd55769886bc651d06b0cc53b0f63bce3c3e27d2604b');
const ZERO = BigInt(0);
const ONE = BigInt(1);
const TWO = BigInt(2);
const THREE = BigInt(3);
const EIGHT = BigInt(8);

interface IAffine { x: bigint; y: bigint; }
interface IJacobian { x: bigint; y: bigint; z: bigint; }

const G: IAffine = {
    x: BigInt('0x6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296'),
    y: BigInt('0x4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5'),
};

function mod(value: bigint): bigint {
    const rest = value % P;
    return rest >= ZERO ? rest : rest + P;
}

function power(base: bigint, exponent: bigint): bigint {
    let result = ONE;
    let square = mod(base);
    let rest = exponent;
    while (rest > ZERO) {
        if (rest & ONE) result = (result * square) % P;
        square = (square * square) % P;
        rest >>= ONE;
    }
    return result;
}

function bytesToBig(bytes: Uint8Array): bigint {
    let value = ZERO;
    for (const byte of bytes) value = (value << EIGHT) | BigInt(byte);
    return value;
}

function bigToBytes(value: bigint, length: number): Uint8Array {
    const bytes = new Uint8Array(length);
    let rest = value;
    for (let at = length - 1; at >= 0; at--) {
        bytes[at] = Number(rest & BigInt(0xff));
        rest >>= EIGHT;
    }
    return bytes;
}

/** A secret scalar in [1, n - 1], drawn until one falls there. */
function randomScalar(): bigint {
    for (;;) {
        const candidate = bytesToBig(randomBytes(32));
        if (candidate > ZERO && candidate < N) return candidate;
    }
}

function isOnCurve(point: IAffine): boolean {
    if (point.x < ZERO || point.x >= P || point.y < ZERO || point.y >= P) return false;
    const left = (point.y * point.y) % P;
    const right = mod(point.x * point.x % P * point.x - THREE * point.x + B);
    return left === right;
}

function decodePoint(bytes: Uint8Array): IAffine {
    const point = {
        x: bytesToBig(bytes.subarray(1, 33)),
        y: bytesToBig(bytes.subarray(33, 65)),
    };
    if (!isOnCurve(point)) throw new Error('The public key of the server is not a point of P-256.');
    return point;
}

function encodePoint(point: IAffine): Uint8Array {
    return concat(new Uint8Array([0x04]), bigToBytes(point.x, 32), bigToBytes(point.y, 32));
}

/** `2 · point` in Jacobian coordinates (a = -3). */
function double(point: IJacobian): IJacobian {
    if (point.z === ZERO || point.y === ZERO) {
        return {
            x: ZERO,
            y: ONE,
            z: ZERO,
        };
    }
    const delta = (point.z * point.z) % P;
    const gamma = (point.y * point.y) % P;
    const beta = (point.x * gamma) % P;
    const alpha = mod(THREE * mod(point.x - delta) * mod(point.x + delta));
    const x = mod(alpha * alpha - EIGHT * beta);
    const z = mod((point.y + point.z) * (point.y + point.z) - gamma - delta);
    const y = mod(alpha * mod(BigInt(4) * beta - x) - EIGHT * ((gamma * gamma) % P));
    return {
        x,
        y,
        z,
    };
}

/** `point + other`, the second one affine. */
function addAffine(point: IJacobian, other: IAffine): IJacobian {
    if (point.z === ZERO) {
        return {
            x: other.x,
            y: other.y,
            z: ONE,
        };
    }
    const z1z1 = (point.z * point.z) % P;
    const u2 = (other.x * z1z1) % P;
    const s2 = (other.y * point.z % P * z1z1) % P;
    const h = mod(u2 - point.x);
    const r = mod(TWO * (s2 - point.y));
    if (h === ZERO) {
        return r === ZERO
            ? double(point)
            : {
                x: ZERO,
                y: ONE,
                z: ZERO,
            };
    }
    const hh = (h * h) % P;
    const i = (BigInt(4) * hh) % P;
    const j = (h * i) % P;
    const v = (point.x * i) % P;
    const x = mod(r * r - j - TWO * v);
    const y = mod(r * mod(v - x) - TWO * point.y * j);
    const z = mod((point.z + h) * (point.z + h) - z1z1 - hh);
    return {
        x,
        y,
        z,
    };
}

function toAffine(point: IJacobian): IAffine {
    if (point.z === ZERO) throw new Error('The point at infinity has no coordinates.');
    const inverse = power(point.z, P - TWO);
    const inverse2 = (inverse * inverse) % P;
    return {
        x: (point.x * inverse2) % P,
        y: (point.y * inverse2 % P * inverse) % P,
    };
}

/** `scalar · point`. */
function multiply(scalar: bigint, point: IAffine): IAffine {
    let result: IJacobian = {
        x: ZERO,
        y: ONE,
        z: ZERO,
    };
    for (let bit = 255; bit >= 0; bit--) {
        result = double(result);
        if ((scalar >> BigInt(bit)) & ONE) result = addAffine(result, point);
    }
    return toAffine(result);
}

// ---- SHA-256, HMAC, HKDF --------------------------------------------------------------------------------------

const K256 = new Uint32Array([
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
]);

export function sha256(data: Uint8Array): Uint8Array {
    const h = new Uint32Array([0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19]);
    const bitLength = data.length * 8;
    const padded = new Uint8Array(((data.length + 9 + 63) >> 6) << 6);
    padded.set(data);
    padded[data.length] = 0x80;
    const view = new DataView(padded.buffer);
    view.setUint32(padded.length - 8, Math.floor(bitLength / 0x100000000));
    view.setUint32(padded.length - 4, bitLength >>> 0);
    const w = new Uint32Array(64);
    for (let block = 0; block < padded.length; block += 64) {
        for (let t = 0; t < 16; t++) w[t] = view.getUint32(block + t * 4);
        for (let t = 16; t < 64; t++) {
            const s0 = ((w[t - 15] >>> 7) | (w[t - 15] << 25)) ^ ((w[t - 15] >>> 18) | (w[t - 15] << 14)) ^ (w[t - 15] >>> 3);
            const s1 = ((w[t - 2] >>> 17) | (w[t - 2] << 15)) ^ ((w[t - 2] >>> 19) | (w[t - 2] << 13)) ^ (w[t - 2] >>> 10);
            w[t] = (w[t - 16] + s0 + w[t - 7] + s1) >>> 0;
        }
        let [a, b, c, d, e, f, g, hh] = h;
        for (let t = 0; t < 64; t++) {
            const s1 = ((e >>> 6) | (e << 26)) ^ ((e >>> 11) | (e << 21)) ^ ((e >>> 25) | (e << 7));
            const ch = (e & f) ^ (~e & g);
            const t1 = (hh + s1 + ch + K256[t] + w[t]) >>> 0;
            const s0 = ((a >>> 2) | (a << 30)) ^ ((a >>> 13) | (a << 19)) ^ ((a >>> 22) | (a << 10));
            const maj = (a & b) ^ (a & c) ^ (b & c);
            const t2 = (s0 + maj) >>> 0;
            hh = g;
            g = f;
            f = e;
            e = (d + t1) >>> 0;
            d = c;
            c = b;
            b = a;
            a = (t1 + t2) >>> 0;
        }
        h[0] = (h[0] + a) >>> 0;
        h[1] = (h[1] + b) >>> 0;
        h[2] = (h[2] + c) >>> 0;
        h[3] = (h[3] + d) >>> 0;
        h[4] = (h[4] + e) >>> 0;
        h[5] = (h[5] + f) >>> 0;
        h[6] = (h[6] + g) >>> 0;
        h[7] = (h[7] + hh) >>> 0;
    }
    const out = new Uint8Array(32);
    const outView = new DataView(out.buffer);
    for (let at = 0; at < 8; at++) outView.setUint32(at * 4, h[at]);
    return out;
}

export function hmacSha256(key: Uint8Array, data: Uint8Array): Uint8Array {
    const block = new Uint8Array(64);
    block.set(key.length > 64 ? sha256(key) : key);
    const inner = new Uint8Array(64);
    const outer = new Uint8Array(64);
    for (let at = 0; at < 64; at++) {
        inner[at] = block[at] ^ 0x36;
        outer[at] = block[at] ^ 0x5c;
    }
    return sha256(concat(outer, sha256(concat(inner, data))));
}

/** HKDF-SHA256 for 32 bytes : one block of the expansion. */
export function hkdfSha256(secret: Uint8Array, salt: Uint8Array, info: Uint8Array): Uint8Array {
    const pseudoRandom = hmacSha256(salt, secret);
    return hmacSha256(pseudoRandom, concat(info, new Uint8Array([1])));
}

// ---- AES-256 and GCM ------------------------------------------------------------------------------------------
//
// A panel served over plain HTTP seals every request here, on the thread of the page : a bundle of 120 MB goes through
// this code. So the loops below read the tables as 32-bit integers, keep what they work on in local variables and
// allocate nothing per block, and GHASH multiplies with a table made once per key instead of bit by bit.

const SBOX = new Uint8Array(256);
const TE0 = new Int32Array(256);
const TE1 = new Int32Array(256);
const TE2 = new Int32Array(256);
const TE3 = new Int32Array(256);

/** Whether a word of a typed array has its lowest byte first : then whole words of the text can be read at once. */
const LITTLE_ENDIAN = new Uint8Array(new Uint32Array([1]).buffer)[0] === 1;

(function makeTables() {
    // The S-box from the inverses of GF(2^8), and the tables of a round (SubBytes, ShiftRows, MixColumns).
    const exp = new Uint8Array(256);
    const log = new Uint8Array(256);
    let value = 1;
    for (let at = 0; at < 255; at++) {
        exp[at] = value;
        log[value] = at;
        value ^= (value << 1) ^ (value & 0x80 ? 0x1b : 0);
        value &= 0xff;
    }
    for (let at = 0; at < 256; at++) {
        let inverse = at === 0 ? 0 : exp[(255 - log[at]) % 255];
        let s = inverse;
        for (let shift = 0; shift < 4; shift++) {
            inverse = ((inverse << 1) | (inverse >>> 7)) & 0xff;
            s ^= inverse;
        }
        SBOX[at] = s ^ 0x63;
    }
    for (let at = 0; at < 256; at++) {
        const s = SBOX[at];
        const s2 = ((s << 1) ^ (s & 0x80 ? 0x1b : 0)) & 0xff;
        const s3 = s2 ^ s;
        const word = (s2 << 24) | (s << 16) | (s << 8) | s3;
        TE0[at] = word;
        TE1[at] = (word >>> 8) | (word << 24);
        TE2[at] = (word >>> 16) | (word << 16);
        TE3[at] = (word >>> 24) | (word << 8);
    }
})();

export class Aes256 {
    /** The round keys. */
    readonly keys = new Int32Array(60);
    /** What multiplies by the hash key in GHASH, made the first time a tag is asked for. */
    private table: Int32Array | null = null;

    constructor(key: Uint8Array) {
        if (key.length !== 32) throw new Error('AES-256 takes a key of 32 bytes.');
        const view = new DataView(key.buffer, key.byteOffset, key.byteLength);
        for (let at = 0; at < 8; at++) this.keys[at] = view.getInt32(at * 4);
        let rcon = 1;
        for (let at = 8; at < 60; at++) {
            let temp = this.keys[at - 1];
            if (at % 8 === 0) {
                temp = ((SBOX[(temp >>> 16) & 0xff] << 24) | (SBOX[(temp >>> 8) & 0xff] << 16) | (SBOX[temp & 0xff] << 8) | SBOX[temp >>> 24]) ^ (rcon << 24);
                rcon = ((rcon << 1) ^ (rcon & 0x80 ? 0x1b : 0)) & 0xff;
            } else if (at % 8 === 4) {
                temp = (SBOX[temp >>> 24] << 24) | (SBOX[(temp >>> 16) & 0xff] << 16) | (SBOX[(temp >>> 8) & 0xff] << 8) | SBOX[temp & 0xff];
            }
            this.keys[at] = this.keys[at - 8] ^ temp;
        }
    }

    /** One block of 16 bytes, as four words big endian. */
    encryptWords(input: Uint32Array, output: Uint32Array) {
        const k = this.keys;
        let s0 = input[0] ^ k[0];
        let s1 = input[1] ^ k[1];
        let s2 = input[2] ^ k[2];
        let s3 = input[3] ^ k[3];
        let at = 4;
        for (let round = 1; round < 14; round++) {
            const t0 = TE0[s0 >>> 24] ^ TE1[(s1 >>> 16) & 0xff] ^ TE2[(s2 >>> 8) & 0xff] ^ TE3[s3 & 0xff] ^ k[at];
            const t1 = TE0[s1 >>> 24] ^ TE1[(s2 >>> 16) & 0xff] ^ TE2[(s3 >>> 8) & 0xff] ^ TE3[s0 & 0xff] ^ k[at + 1];
            const t2 = TE0[s2 >>> 24] ^ TE1[(s3 >>> 16) & 0xff] ^ TE2[(s0 >>> 8) & 0xff] ^ TE3[s1 & 0xff] ^ k[at + 2];
            const t3 = TE0[s3 >>> 24] ^ TE1[(s0 >>> 16) & 0xff] ^ TE2[(s1 >>> 8) & 0xff] ^ TE3[s2 & 0xff] ^ k[at + 3];
            s0 = t0;
            s1 = t1;
            s2 = t2;
            s3 = t3;
            at += 4;
        }
        output[0] = ((SBOX[s0 >>> 24] << 24) | (SBOX[(s1 >>> 16) & 0xff] << 16) | (SBOX[(s2 >>> 8) & 0xff] << 8) | SBOX[s3 & 0xff]) ^ k[at];
        output[1] = ((SBOX[s1 >>> 24] << 24) | (SBOX[(s2 >>> 16) & 0xff] << 16) | (SBOX[(s3 >>> 8) & 0xff] << 8) | SBOX[s0 & 0xff]) ^ k[at + 1];
        output[2] = ((SBOX[s2 >>> 24] << 24) | (SBOX[(s3 >>> 16) & 0xff] << 16) | (SBOX[(s0 >>> 8) & 0xff] << 8) | SBOX[s1 & 0xff]) ^ k[at + 2];
        output[3] = ((SBOX[s3 >>> 24] << 24) | (SBOX[(s0 >>> 16) & 0xff] << 16) | (SBOX[(s1 >>> 8) & 0xff] << 8) | SBOX[s2 & 0xff]) ^ k[at + 3];
    }

    /** The table of GHASH of this key ([`ghashTableOf`]). */
    ghashTable(): Int32Array {
        if (!this.table) {
            const h = new Uint32Array(4);
            this.encryptWords(new Uint32Array(4), h);
            this.table = ghashTableOf(h);
        }
        return this.table;
    }
}

/**
 * `byte · x^(8 · place) · H` in GF(2^128) as GCM defines it (bits taken most significant first), for every byte in every
 * place of a block : 16 places of 256 values of 4 words. A block is multiplied by H by adding up one entry per byte.
 */
function ghashTableOf(h: Uint32Array): Int32Array {
    const table = new Int32Array(16 * 256 * 4);
    let v0 = h[0] | 0;
    let v1 = h[1] | 0;
    let v2 = h[2] | 0;
    let v3 = h[3] | 0;
    // v is H · x^bit : it counts for every byte which has this bit set, in the place of the bit.
    for (let bit = 0; bit < 128; bit++) {
        const place = (bit >>> 3) << 10;
        const mask = 0x80 >>> (bit & 7);
        for (let byte = 0; byte < 256; byte++) {
            if (byte & mask) {
                const entry = place | (byte << 2);
                table[entry] ^= v0;
                table[entry + 1] ^= v1;
                table[entry + 2] ^= v2;
                table[entry + 3] ^= v3;
            }
        }
        const carry = v3 & 1;
        v3 = (v3 >>> 1) | (v2 << 31);
        v2 = (v2 >>> 1) | (v1 << 31);
        v1 = (v1 >>> 1) | (v0 << 31);
        v0 >>>= 1;
        if (carry) v0 ^= 0xe1000000;
    }
    return table;
}

class GHash {
    private s0 = 0;
    private s1 = 0;
    private s2 = 0;
    private s3 = 0;

    constructor(private readonly table: Int32Array) {
    }

    update(bytes: Uint8Array) {
        const whole = bytes.length - (bytes.length % 16);
        if (whole) this.blocks(bytes, whole);
        if (whole !== bytes.length) {
            const last = new Uint8Array(16);
            last.set(bytes.subarray(whole));
            this.blocks(last, 16);
        }
    }

    private blocks(b: Uint8Array, length: number) {
        const t = this.table;
        let s0 = this.s0;
        let s1 = this.s1;
        let s2 = this.s2;
        let s3 = this.s3;
        for (let at = 0; at < length; at += 16) {
            s0 ^= (b[at] << 24) | (b[at + 1] << 16) | (b[at + 2] << 8) | b[at + 3];
            s1 ^= (b[at + 4] << 24) | (b[at + 5] << 16) | (b[at + 6] << 8) | b[at + 7];
            s2 ^= (b[at + 8] << 24) | (b[at + 9] << 16) | (b[at + 10] << 8) | b[at + 11];
            s3 ^= (b[at + 12] << 24) | (b[at + 13] << 16) | (b[at + 14] << 8) | b[at + 15];
            const e0 = (s0 >>> 22) & 0x3fc;
            const e1 = 0x400 | ((s0 >>> 14) & 0x3fc);
            const e2 = 0x800 | ((s0 >>> 6) & 0x3fc);
            const e3 = 0xc00 | ((s0 << 2) & 0x3fc);
            const e4 = 0x1000 | ((s1 >>> 22) & 0x3fc);
            const e5 = 0x1400 | ((s1 >>> 14) & 0x3fc);
            const e6 = 0x1800 | ((s1 >>> 6) & 0x3fc);
            const e7 = 0x1c00 | ((s1 << 2) & 0x3fc);
            const e8 = 0x2000 | ((s2 >>> 22) & 0x3fc);
            const e9 = 0x2400 | ((s2 >>> 14) & 0x3fc);
            const e10 = 0x2800 | ((s2 >>> 6) & 0x3fc);
            const e11 = 0x2c00 | ((s2 << 2) & 0x3fc);
            const e12 = 0x3000 | ((s3 >>> 22) & 0x3fc);
            const e13 = 0x3400 | ((s3 >>> 14) & 0x3fc);
            const e14 = 0x3800 | ((s3 >>> 6) & 0x3fc);
            const e15 = 0x3c00 | ((s3 << 2) & 0x3fc);
            s0 = t[e0] ^ t[e1] ^ t[e2] ^ t[e3] ^ t[e4] ^ t[e5] ^ t[e6] ^ t[e7] ^ t[e8] ^ t[e9] ^ t[e10] ^ t[e11] ^ t[e12] ^ t[e13] ^ t[e14] ^ t[e15];
            s1 = t[e0 + 1] ^ t[e1 + 1] ^ t[e2 + 1] ^ t[e3 + 1] ^ t[e4 + 1] ^ t[e5 + 1] ^ t[e6 + 1] ^ t[e7 + 1] ^ t[e8 + 1] ^ t[e9 + 1] ^ t[e10 + 1] ^ t[e11 + 1] ^ t[e12 + 1] ^ t[e13 + 1] ^ t[e14 + 1] ^ t[e15 + 1];
            s2 = t[e0 + 2] ^ t[e1 + 2] ^ t[e2 + 2] ^ t[e3 + 2] ^ t[e4 + 2] ^ t[e5 + 2] ^ t[e6 + 2] ^ t[e7 + 2] ^ t[e8 + 2] ^ t[e9 + 2] ^ t[e10 + 2] ^ t[e11 + 2] ^ t[e12 + 2] ^ t[e13 + 2] ^ t[e14 + 2] ^ t[e15 + 2];
            s3 = t[e0 + 3] ^ t[e1 + 3] ^ t[e2 + 3] ^ t[e3 + 3] ^ t[e4 + 3] ^ t[e5 + 3] ^ t[e6 + 3] ^ t[e7 + 3] ^ t[e8 + 3] ^ t[e9 + 3] ^ t[e10 + 3] ^ t[e11 + 3] ^ t[e12 + 3] ^ t[e13 + 3] ^ t[e14 + 3] ^ t[e15 + 3];
        }
        this.s0 = s0;
        this.s1 = s1;
        this.s2 = s2;
        this.s3 = s3;
    }

    /** The hash : the lengths of what was hashed, in bits, as the last block. */
    finish(aadLength: number, textLength: number): Uint32Array {
        const lengths = new Uint8Array(16);
        const view = new DataView(lengths.buffer);
        view.setUint32(0, Math.floor(aadLength * 8 / 0x100000000));
        view.setUint32(4, (aadLength * 8) >>> 0);
        view.setUint32(8, Math.floor(textLength * 8 / 0x100000000));
        view.setUint32(12, (textLength * 8) >>> 0);
        this.update(lengths);
        return new Uint32Array([this.s0, this.s1, this.s2, this.s3]);
    }
}

/** A word with its bytes the other way round. */
function swapped(word: number): number {
    return (word >>> 24) | ((word >>> 8) & 0xff00) | ((word << 8) & 0xff0000) | (word << 24);
}

/** CTR of GCM from the counter block after J0, applied to `input`. */
function gcmCtr(aes: Aes256, nonce: Uint8Array, input: Uint8Array): Uint8Array {
    const output = new Uint8Array(input.length);
    const k = aes.keys;
    const k0 = k[0];
    const k1 = k[1];
    const k2 = k[2];
    const k3 = k[3];
    const n0 = ((nonce[0] << 24) | (nonce[1] << 16) | (nonce[2] << 8) | nonce[3]) ^ k0;
    const n1 = ((nonce[4] << 24) | (nonce[5] << 16) | (nonce[6] << 8) | nonce[7]) ^ k1;
    const n2 = ((nonce[8] << 24) | (nonce[9] << 16) | (nonce[10] << 8) | nonce[11]) ^ k2;
    const blocks = input.length >>> 4;
    // Whole words at once where the text lies on the boundary of a word, which is how it comes from `concat`.
    const direct = LITTLE_ENDIAN && (input.byteOffset & 3) === 0;
    const inWords = direct ? new Int32Array(input.buffer, input.byteOffset, blocks * 4) : null;
    const outWords = direct ? new Int32Array(output.buffer, 0, blocks * 4) : null;
    let counter = 1;
    let word = 0;
    const tail = new Uint8Array(16);
    for (let block = 0; block <= blocks; block++) {
        const at = block << 4;
        if (block === blocks && at === input.length) break;
        counter = (counter + 1) | 0;
        let s0 = n0;
        let s1 = n1;
        let s2 = n2;
        let s3 = counter ^ k3;
        let r = 4;
        for (let round = 1; round < 14; round++) {
            const t0 = TE0[s0 >>> 24] ^ TE1[(s1 >>> 16) & 0xff] ^ TE2[(s2 >>> 8) & 0xff] ^ TE3[s3 & 0xff] ^ k[r];
            const t1 = TE0[s1 >>> 24] ^ TE1[(s2 >>> 16) & 0xff] ^ TE2[(s3 >>> 8) & 0xff] ^ TE3[s0 & 0xff] ^ k[r + 1];
            const t2 = TE0[s2 >>> 24] ^ TE1[(s3 >>> 16) & 0xff] ^ TE2[(s0 >>> 8) & 0xff] ^ TE3[s1 & 0xff] ^ k[r + 2];
            const t3 = TE0[s3 >>> 24] ^ TE1[(s0 >>> 16) & 0xff] ^ TE2[(s1 >>> 8) & 0xff] ^ TE3[s2 & 0xff] ^ k[r + 3];
            s0 = t0;
            s1 = t1;
            s2 = t2;
            s3 = t3;
            r += 4;
        }
        const w0 = ((SBOX[s0 >>> 24] << 24) | (SBOX[(s1 >>> 16) & 0xff] << 16) | (SBOX[(s2 >>> 8) & 0xff] << 8) | SBOX[s3 & 0xff]) ^ k[r];
        const w1 = ((SBOX[s1 >>> 24] << 24) | (SBOX[(s2 >>> 16) & 0xff] << 16) | (SBOX[(s3 >>> 8) & 0xff] << 8) | SBOX[s0 & 0xff]) ^ k[r + 1];
        const w2 = ((SBOX[s2 >>> 24] << 24) | (SBOX[(s3 >>> 16) & 0xff] << 16) | (SBOX[(s0 >>> 8) & 0xff] << 8) | SBOX[s1 & 0xff]) ^ k[r + 2];
        const w3 = ((SBOX[s3 >>> 24] << 24) | (SBOX[(s0 >>> 16) & 0xff] << 16) | (SBOX[(s1 >>> 8) & 0xff] << 8) | SBOX[s2 & 0xff]) ^ k[r + 3];
        if (block < blocks && inWords && outWords) {
            outWords[word] = inWords[word] ^ swapped(w0);
            outWords[word + 1] = inWords[word + 1] ^ swapped(w1);
            outWords[word + 2] = inWords[word + 2] ^ swapped(w2);
            outWords[word + 3] = inWords[word + 3] ^ swapped(w3);
            word += 4;
        } else {
            const stream = new DataView(tail.buffer);
            stream.setInt32(0, w0);
            stream.setInt32(4, w1);
            stream.setInt32(8, w2);
            stream.setInt32(12, w3);
            const end = Math.min(at + 16, input.length);
            for (let offset = at; offset < end; offset++) output[offset] = input[offset] ^ tail[offset - at];
        }
    }
    return output;
}

function gcmTag(aes: Aes256, nonce: Uint8Array, aad: Uint8Array, ciphertext: Uint8Array): Uint8Array {
    const ghash = new GHash(aes.ghashTable());
    ghash.update(aad);
    ghash.update(ciphertext);
    const s = ghash.finish(aad.length, ciphertext.length);
    const j0 = new Uint32Array(4);
    const nonceView = new DataView(nonce.buffer, nonce.byteOffset, nonce.byteLength);
    for (let index = 0; index < 3; index++) j0[index] = nonceView.getUint32(index * 4);
    j0[3] = 1;
    const encryptedJ0 = new Uint32Array(4);
    aes.encryptWords(j0, encryptedJ0);
    const tag = new Uint8Array(16);
    const view = new DataView(tag.buffer);
    for (let index = 0; index < 4; index++) view.setUint32(index * 4, (s[index] ^ encryptedJ0[index]) >>> 0);
    return tag;
}

/** AES-256-GCM of `plain` with a nonce of 12 bytes : the nonce, the ciphertext, the tag. */
export function gcmSeal(aes: Aes256 | Uint8Array, nonce: Uint8Array, aad: Uint8Array, plain: Uint8Array): Uint8Array {
    const cipher = aes instanceof Aes256 ? aes : new Aes256(aes);
    const ciphertext = gcmCtr(cipher, nonce, plain);
    return concat(nonce, ciphertext, gcmTag(cipher, nonce, aad, ciphertext));
}

/** What [`gcmSeal`] sealed, or an error when the tag does not fit. */
export function gcmOpen(aes: Aes256 | Uint8Array, aad: Uint8Array, sealed: Uint8Array): Uint8Array {
    if (sealed.length < NONCE_LEN + TAG_LEN) throw new Error('The message is too short.');
    const cipher = aes instanceof Aes256 ? aes : new Aes256(aes);
    const nonce = sealed.subarray(0, NONCE_LEN);
    const ciphertext = sealed.subarray(NONCE_LEN, sealed.length - TAG_LEN);
    const expected = gcmTag(cipher, nonce, aad, ciphertext);
    const given = sealed.subarray(sealed.length - TAG_LEN);
    let difference = 0;
    for (let at = 0; at < TAG_LEN; at++) difference |= expected[at] ^ given[at];
    if (difference !== 0) throw new Error('The message is not one of this session.');
    return gcmCtr(cipher, nonce, ciphertext);
}

// ---- gzip -----------------------------------------------------------------------------------------------------

/** Whether the browser can read gzip (`DecompressionStream`) : the server compresses large answers then. */
export function canGunzip(): boolean {
    return typeof (<any>globalThis).DecompressionStream !== 'undefined';
}

export async function gunzip(bytes: Uint8Array): Promise<Uint8Array> {
    const stream = new Blob([bytes]).stream().pipeThrough(new (<any>globalThis).DecompressionStream('gzip'));
    return new Uint8Array(await new Response(stream).arrayBuffer());
}
