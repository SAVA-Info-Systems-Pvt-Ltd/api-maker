import * as crypto from 'crypto';
import { exportedOf, handshakeUrlOf, isSameProof, newKeyPair, open, proofOf, seal, secureAddressOf, WsSealing } from './channel';

/** The encrypted channel of the local client gives the bytes the server gives (`crates/am-crypto/src/channel.rs`). */
describe('the encrypted channel', () => {
    test('the key of a session, a sealed message and the value of a session are the ones of the server', () => {
        // The vectors of `web_crypto_reads_the_same` and `a_value_of_the_session_is_the_hmac_of_its_label`.
        const secret = Buffer.from(Array.from({ length: 32 }, (_, i) => i));
        const salt = Buffer.from(Array.from({ length: 130 }, (_, i) => i % 256));
        const key = Buffer.from(crypto.hkdfSync('sha256', secret, salt, Buffer.from('am-sc1 session key'), 32));
        expect(key.toString('base64url')).toBe('C646usQQPLDiPUGxxTs-82K9nK0-195OgqvryU6DJDI');
        const sealed = Buffer.from('CQkJCQkJCQkJCQkJ3ze4tWQqJF-hCRnQXU-kVP1ubgi9_crR9M0Q', 'base64url');
        expect(open(key, Buffer.from('am-sc1 request'), sealed).toString()).toBe('{"m":"GET"}');
        expect(exportedOf(Buffer.alloc(32, 3)).toString('base64url')).toBe('qvo-5w127IzFW0c6IjlZ0B2snEJilC3NlXNbErfAjio');
    });

    test('both sides of a handshake agree on the key', () => {
        const client = newKeyPair();
        expect(client.publicKey).toHaveLength(65);
        expect(client.publicKey[0]).toBe(4);
        const ecdh = crypto.createECDH('prime256v1');
        const server = ecdh.generateKeys();
        const ours = Buffer.from(crypto.hkdfSync('sha256', ecdh.computeSecret(client.publicKey), Buffer.concat([client.publicKey, server]), Buffer.from('am-sc1 session key'), 32));
        expect(client.agree(server).equals(ours)).toBe(true);
        expect(() => client.agree(Buffer.alloc(64, 4))).toThrow('uncompressed point');
    });

    test('a message is opened with its key and its additional data only, once, in its order', () => {
        const key = crypto.randomBytes(32);
        const sealed = seal(key, Buffer.from('a'), Buffer.from('hello'));
        expect(open(key, Buffer.from('a'), sealed).toString()).toBe('hello');
        expect(() => open(key, Buffer.from('b'), sealed)).toThrow();
        expect(() => open(crypto.randomBytes(32), Buffer.from('a'), sealed)).toThrow();
        const changed = Buffer.from(sealed);
        changed[14] ^= 1;
        expect(() => open(key, Buffer.from('a'), changed)).toThrow();
        // A socket : each direction counts its messages, a message read out of its place can not be opened.
        const client = new WsSealing(key);
        const fromServer = (n: number, text: string) => seal(key, Buffer.from(`am-sc1 ws s2c ${n}`), Buffer.from(text));
        const second = fromServer(1, 'second');
        expect(() => client.open(second)).toThrow();
        expect(client.open(fromServer(0, 'first'))).toBe('first');
        expect(client.open(second)).toBe('second');
        expect(() => client.open('text')).toThrow('in the clear');
        expect(open(key, Buffer.from('am-sc1 ws c2s 0'), client.seal('one')).toString()).toBe('one');
        expect(open(key, Buffer.from('am-sc1 ws c2s 1'), client.seal('two')).toString()).toBe('two');
    });

    test('the proofs of the sync token are bound to the session', () => {
        const one = exportedOf(Buffer.alloc(32, 1));
        const two = exportedOf(Buffer.alloc(32, 2));
        expect(proofOf('t', 'am-lc1 client ', one)).not.toBe(proofOf('t', 'am-lc1 client ', two));
        expect(proofOf('t', 'am-lc1 client ', one)).not.toBe(proofOf('t', 'am-lc1 server ', one));
        expect(proofOf('t', 'am-lc1 client ', one)).not.toBe(proofOf('u', 'am-lc1 client ', one));
        // The vector of the test of the server : HMAC(token, label | value of the session).
        expect(proofOf('the-sync-token', 'am-lc1 client ', exportedOf(Buffer.alloc(32, 3)))).toBe('k8IMOyKZEfV5QxBUihi-izzq_h9128FFCJDaZgRiNWI');
        expect(proofOf('the-sync-token', 'am-lc1 server ', exportedOf(Buffer.alloc(32, 3)))).toBe('54635VUqkgBA2OS5kfT02suvNOZ6L7PDWeXRToRhmGY');
        expect(isSameProof('abc', 'abc')).toBe(true);
        for (const given of ['abd', 'ab', '', undefined, null, 5]) expect(isSameProof(given, 'abc')).toBe(false);
        expect(isSameProof('', '')).toBe(false);
    });

    test('the handshake goes to the address of the socket for HTTP, the socket carries a ticket and a sealed query', () => {
        expect(handshakeUrlOf('ws://127.0.0.1:48246')).toBe('http://127.0.0.1:48246/api/secure/handshake');
        expect(handshakeUrlOf('wss://ws.example.com/')).toBe('https://ws.example.com/api/secure/handshake');
        expect(handshakeUrlOf('wss://example.com/am/?x=1#y')).toBe('https://example.com/am/api/secure/handshake');
        const key = crypto.randomBytes(32);
        const address = secureAddressOf('wss://example.com/am', { key, ticket: 'the-ticket', exported: exportedOf(key) }, 'authTokenInfo=x&syncProof=p&user-path=admin');
        const url = new URL(address);
        expect(url.searchParams.get('amsc')).toBe('the-ticket');
        expect(open(key, Buffer.from('am-sc1 ws query'), Buffer.from(url.searchParams.get('q'), 'base64url')).toString()).toBe('authTokenInfo=x&syncProof=p&user-path=admin');
        expect(address).not.toContain('user-path');
        expect(secureAddressOf('wss://example.com/?a=1', { key, ticket: 't', exported: exportedOf(key) }, 'q')).toMatch(/^wss:\/\/example\.com\/\?a=1&amsc=t&q=/);
    });
});
