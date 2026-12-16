/* eslint-disable */
// The AES-256-GCM a panel served over plain HTTP seals its requests with (`common/app/services/secure-crypto.ts`, where
// the browser gives no Web Crypto) : the same bytes as OpenSSL, and quick enough for a bundle of 120 MB to go through it
// without freezing the page.
//
//   node --test tests/
const test = require('node:test');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const source = path.join(__dirname, '../../common/app/services/secure-crypto.ts');
const { outputText } = ts.transpileModule(fs.readFileSync(source, 'utf8'), {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    fileName: source,
});
const module_ = { exports: {} };
new Function('module', 'exports', outputText)(module_, module_.exports);
const { Aes256, gcmOpen, gcmSeal, fallbackSealKey } = module_.exports;

function openssl(key, nonce, aad, plain) {
    const cipher = crypto.createCipheriv('aes-256-gcm', key, nonce);
    cipher.setAAD(aad);
    return Buffer.concat([nonce, cipher.update(plain), cipher.final(), cipher.getAuthTag()]);
}

test('the same bytes as OpenSSL, at every length around a block, wherever the text lies in its buffer', () => {
    for (const length of [0, 1, 3, 4, 15, 16, 17, 31, 32, 33, 48, 64, 100, 255, 4096, 65537]) {
        for (const aadLength of [0, 1, 14, 16, 17, 40]) {
            for (const offset of [0, 1, 2, 3, 4, 12]) {
                const key = crypto.randomBytes(32);
                const nonce = crypto.randomBytes(12);
                const aad = crypto.randomBytes(aadLength);
                const buffer = new Uint8Array(length + offset);
                buffer.set(crypto.randomBytes(length), offset);
                const plain = buffer.subarray(offset, offset + length);
                const real = openssl(key, nonce, aad, plain);
                const sealed = gcmSeal(new Uint8Array(key), new Uint8Array(nonce), new Uint8Array(aad), plain);
                assert.ok(real.equals(Buffer.from(sealed)), `${length} bytes, ${aadLength} of additional data, at ${offset}`);
                assert.ok(Buffer.from(gcmOpen(new Uint8Array(key), new Uint8Array(aad), new Uint8Array(real))).equals(Buffer.from(plain)));
            }
        }
    }
});

test('a message which was changed is not opened', () => {
    const key = new Uint8Array(32).fill(3);
    const aad = new TextEncoder().encode('am-sc1 request');
    const sealed = gcmSeal(key, new Uint8Array(12).fill(1), aad, new TextEncoder().encode('a bundle'));
    for (const at of [0, 12, sealed.length - 1]) {
        const changed = sealed.slice();
        changed[at] ^= 1;
        assert.throws(() => gcmOpen(key, aad, changed), /not one of this session/);
    }
    assert.throws(() => gcmOpen(key, new TextEncoder().encode('other'), sealed), /not one of this session/);
    assert.throws(() => gcmOpen(key, aad, new Uint8Array(28)), /not one of this session/);
    assert.throws(() => gcmOpen(key, aad, new Uint8Array(27)), /too short/);
});

test('the key of a session seals and opens many messages', async () => {
    const key = new Uint8Array(32).fill(9);
    const session = fallbackSealKey(key);
    const aad = new TextEncoder().encode('aad');
    for (const size of [0, 10, 1000]) {
        const plain = new Uint8Array(size).fill(7);
        const sealed = await session.seal(aad, plain);
        assert.equal(sealed.length, size + 28);
        assert.deepEqual(await session.open(aad, sealed), plain);
    }
});

/** What GHASH did for a block before it had a table for its key : the 128 steps of its definition, one bit at a time. */
function multiplyBitByBit(x, y) {
    let z0 = 0; let z1 = 0; let z2 = 0; let z3 = 0;
    let v0 = y[0]; let v1 = y[1]; let v2 = y[2]; let v3 = y[3];
    for (let word = 0; word < 4; word++) {
        const bits = x[word];
        for (let bit = 31; bit >= 0; bit--) {
            if ((bits >>> bit) & 1) {
                z0 ^= v0;
                z1 ^= v1;
                z2 ^= v2;
                z3 ^= v3;
            }
            const carry = v3 & 1;
            v3 = (v3 >>> 1) | (v2 << 31);
            v2 = (v2 >>> 1) | (v1 << 31);
            v1 = (v1 >>> 1) | (v0 << 31);
            v0 = v0 >>> 1;
            if (carry) v0 ^= 0xe1000000;
        }
    }
    x[0] = z0;
    x[1] = z1;
    x[2] = z2;
    x[3] = z3;
}

/** GHASH of whole blocks, bit by bit. */
function ghashBitByBit(bytes) {
    const key = new Uint32Array([0x66e94bd4, 0xef8a2c3b, 0x884cfa59, 0xca342b2e]);
    const state = new Uint32Array(4);
    const words = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    for (let at = 0; at + 16 <= bytes.length; at += 16) {
        for (let word = 0; word < 4; word++) state[word] ^= words.getUint32(at + word * 4);
        multiplyBitByBit(state, key);
    }
    return state;
}

test('a piece of a bundle is sealed quickly : the page stays responsive and the connection is what limits an upload', () => {
    const aes = new Aes256(new Uint8Array(32).fill(5));
    const piece = new Uint8Array(4 * 1024 * 1024);
    const aad = new TextEncoder().encode('am-sc1 request');
    const seal = () => gcmSeal(aes, new Uint8Array(12), aad, piece);
    const hash = () => ghashBitByBit(piece);
    const timed = (work) => {
        const started = performance.now();
        work();
        return performance.now() - started;
    };
    // Warmed : what a long upload runs.
    for (let times = 0; times < 3; times++) {
        seal();
        hash();
    }
    // In turns, and the best of each : a machine busy with other work slows both, and any machine does them at one pace. All of
    // the sealing takes a fifth of what the hash alone took bit by bit, here and under load : far from what a slower way would.
    let sealed = Infinity;
    let bitByBit = Infinity;
    for (let times = 0; times < 6; times++) {
        sealed = Math.min(sealed, timed(seal));
        bitByBit = Math.min(bitByBit, timed(hash));
    }
    assert.ok(sealed < bitByBit / 2, `${sealed.toFixed(0)} ms for a piece of 4 MiB ; its hash alone, bit by bit, ${bitByBit.toFixed(0)} ms`);
});
