import { gunzipSync } from 'zlib';
import { request } from 'undici/index.js';

/**
 * The encrypted channel of the admin panel (am-sc1 : `crates/am-server/src/secure.rs` of the server, and
 * `common/app/services/secure-channel-c.s.ts` of the admin panel, which every request of the panel goes through).
 * A row sends its call here when it asks as the page of API testing of the panel does : `x-am-meta` is answered there
 * only, inside the channel and with the token of an administrator.
 *
 * ECDH on P-256 for the key of a session, HKDF-SHA256 to derive it, AES-256-GCM for every message, as the panel does
 * with Web Crypto, which Node.js has too.
 */

const VERSION = 1;
const HANDSHAKE_PATH = '/api/secure/handshake';
const REQUEST_PATH = '/api/secure/request';
const TICKET_HEADER = 'x-am-secure';
const ERROR_HEADER = 'x-am-secure-error';
const NONCE_LEN = 12;

const encoder = new TextEncoder();
const decoder = new TextDecoder();
const AAD_REQUEST = encoder.encode('am-sc1 request');
const AAD_RESPONSE = encoder.encode('am-sc1 response');
const SESSION_INFO = encoder.encode('am-sc1 session key');

interface ISession {
    key: CryptoKey;
    ticket: string;
    /** What to add to the clock of this machine to have the one of the server. */
    offsetMs: number;
    /** How many requests the session sent : each says its place among them, which the server takes once. */
    sent: number;
}

/** What `undici.request` gives the tests : the status, the headers and the body, read as JSON when it is JSON. */
export interface IPanelAnswer {
    statusCode: number;
    headers: Record<string, string>;
    body: any;
}

class PanelChannel {
    /** A session per server, started once. */
    private sessions = new Map<string, Promise<ISession>>();

    private async start(base: string): Promise<ISession> {
        const subtle = globalThis.crypto.subtle;
        const pair = <CryptoKeyPair>await subtle.generateKey({ name: 'ECDH', namedCurve: 'P-256' }, false, ['deriveBits']);
        const publicKey = new Uint8Array(await subtle.exportKey('raw', pair.publicKey));
        const response = await request(base + HANDSHAKE_PATH, {
            method: 'POST',
            headers: { 'content-type': 'application/json' },
            body: JSON.stringify({ v: VERSION, key: Buffer.from(publicKey).toString('base64url') }),
        });
        const answer: any = await response.body.json().catch(() => null);
        const data = answer?.data;
        if (response.statusCode !== 200 || !data?.key || !data?.ticket) {
            throw new Error(`The encrypted channel of the panel did not start : ${response.statusCode} ${JSON.stringify(answer)}`);
        }
        const serverKey = new Uint8Array(Buffer.from(data.key, 'base64url'));
        const server = await subtle.importKey('raw', serverKey, { name: 'ECDH', namedCurve: 'P-256' }, false, []);
        const shared = await subtle.deriveBits({ name: 'ECDH', public: server }, pair.privateKey, 256);
        const base_key = await subtle.importKey('raw', shared, 'HKDF', false, ['deriveKey']);
        // The salt : the public key of this side, then the one of the server.
        const salt = Buffer.concat([publicKey, serverKey]);
        const key = await subtle.deriveKey(
            { name: 'HKDF', hash: 'SHA-256', salt, info: SESSION_INFO },
            base_key,
            { name: 'AES-GCM', length: 256 },
            false,
            ['encrypt', 'decrypt'],
        );
        return { key, ticket: data.ticket, offsetMs: typeof data.now === 'number' ? data.now - Date.now() : 0, sent: 0 };
    }

    private session(base: string): Promise<ISession> {
        let started = this.sessions.get(base);
        if (!started) {
            started = this.start(base);
            this.sessions.set(base, started);
            started.catch(() => this.sessions.delete(base));
        }
        return started;
    }

    /**
     * A request sent inside the channel, as the panel sends one : its method, the path and the query of `fullUrl`, its
     * headers (names in lower case, values as texts), its body. The answer opened.
     */
    async send(method: string, fullUrl: string, headers: Record<string, any>, body: string, timeout: number): Promise<IPanelAnswer> {
        const url = new URL(fullUrl);
        const sent: Record<string, string> = {};
        for (const [name, value] of Object.entries(headers || {})) {
            if (value === undefined || value === null) continue;
            sent[name.toLowerCase()] = String(value);
        }
        const subtle = globalThis.crypto.subtle;
        for (let attempt = 0; ; attempt++) {
            const pending = this.session(url.origin);
            const session = await pending;
            const head = encoder.encode(JSON.stringify({
                m: method.toUpperCase(),
                u: url.pathname + url.search,
                h: sent,
                t: Date.now() + session.offsetMs,
                c: ++session.sent,
                n: Buffer.from(globalThis.crypto.getRandomValues(new Uint8Array(16))).toString('base64url'),
                z: 1,
            }));
            const length = Buffer.alloc(4);
            length.writeUInt32BE(head.length);
            const plain = Buffer.concat([length, head, encoder.encode(body)]);
            const nonce = globalThis.crypto.getRandomValues(new Uint8Array(NONCE_LEN));
            const cipher = new Uint8Array(await subtle.encrypt({ name: 'AES-GCM', iv: nonce, additionalData: AAD_REQUEST, tagLength: 128 }, session.key, plain));
            const sealed = Buffer.concat([nonce, cipher]);
            const response = await request(url.origin + REQUEST_PATH, {
                method: 'POST',
                headers: { 'content-type': 'application/octet-stream', [TICKET_HEADER]: session.ticket },
                body: sealed,
                headersTimeout: timeout,
                bodyTimeout: timeout,
            });
            const bytes = Buffer.from(await response.body.arrayBuffer());
            const problem = response.headers[ERROR_HEADER];
            // A session which is over, or clocks which drifted : once more in a new session.
            if (problem && attempt === 0 && (problem === 'session' || problem === 'clock')) {
                if (this.sessions.get(url.origin) === pending) this.sessions.delete(url.origin);
                continue;
            }
            if (problem || response.statusCode !== 200) {
                throw new Error(`The encrypted channel of the panel refused the request : ${response.statusCode} ${problem || ''} ${bytes.toString()}`);
            }
            // The answer names the nonce of its request.
            const opened = Buffer.from(await subtle.decrypt(
                { name: 'AES-GCM', iv: bytes.subarray(0, NONCE_LEN), additionalData: Buffer.concat([AAD_RESPONSE, nonce]), tagLength: 128 },
                session.key,
                bytes.subarray(NONCE_LEN),
            ));
            const headLength = opened.readUInt32BE(0);
            const inner = JSON.parse(decoder.decode(opened.subarray(4, 4 + headLength)));
            let answer = opened.subarray(4 + headLength);
            if (inner.z === 1) answer = gunzipSync(answer);
            const text = decoder.decode(answer);
            let parsed: any;
            try {
                parsed = JSON.parse(text || '{}');
            } catch (e) {
                parsed = text;
            }
            return { statusCode: Number(inner.s) || 0, headers: inner.h || {}, body: parsed };
        }
    }
}

const panelChannel = new PanelChannel();
export default panelChannel;
