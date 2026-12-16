import * as crypto from 'crypto';

/**
 * The encrypted channel of API Maker (am-sc1, `crates/am-server/src/secure.rs` and `crates/am-crypto/src/channel.rs`
 * of this repository), as the admin panel speaks it : the local client and the server agree on a key for each
 * connection (ECDH on P-256, HKDF-SHA256), the query string of the socket and every message are sealed with it
 * (AES-256-GCM), and each message names its direction and its place in it, so none is read out of its order or twice.
 *
 * The sync token never travels. The local client proves that it knows it with an HMAC bound to the session
 * ("syncProof" of the query), and the server proves it in its turn ("syncProof" of CONNECTED) : who stands between
 * the two has a session with each side and the key of neither, so it reads nothing, takes no proof elsewhere, and is
 * not taken for the server. Bundled into the local client like the other utils.
 */

export const HANDSHAKE_PATH = '/api/secure/handshake';
/** The close code of a socket whose session is over : the next connection starts a new one. */
export const SESSION_OVER = 4001;
const VERSION = 1;
const NONCE_LEN = 12;
const TAG_LEN = 16;
const PUBLIC_KEY_LEN = 65;
const SESSION_INFO = Buffer.from('am-sc1 session key');
const AAD_WS_QUERY = Buffer.from('am-sc1 ws query');
/** What the proofs of the sync token are bound to : the value of the session for this label. */
const EXPORT_LABEL = Buffer.from('am-lc1 exporter');
export const CLIENT_PROOF = 'am-lc1 client ';
export const SERVER_PROOF = 'am-lc1 server ';

/** A session of the channel : its key, the ticket the server opens it with, what the proofs are bound to. */
export interface ISecureSession {
    key: Buffer;
    ticket: string;
    exported: Buffer;
}

/** The key pair of the local client for one session. */
export function newKeyPair(): { publicKey: Buffer; agree(serverPublicKey: Buffer): Buffer } {
    const ecdh = crypto.createECDH('prime256v1');
    const publicKey = ecdh.generateKeys(); // uncompressed : 0x04, x, y.
    return {
        publicKey,
        agree(serverPublicKey: Buffer): Buffer {
            if (serverPublicKey.length !== PUBLIC_KEY_LEN || serverPublicKey[0] !== 0x04) throw new Error('the public key of the server is not an uncompressed point of P-256');
            const shared = ecdh.computeSecret(serverPublicKey);
            // HKDF-SHA256, the salt being both public keys (the one of the client first).
            return Buffer.from(crypto.hkdfSync('sha256', shared, Buffer.concat([publicKey, serverPublicKey]), SESSION_INFO, 32));
        },
    };
}

/** `plain` sealed : a new random nonce, the ciphertext, its tag. */
export function seal(key: Buffer, aad: Uint8Array, plain: Uint8Array): Buffer {
    const nonce = crypto.randomBytes(NONCE_LEN);
    const cipher = crypto.createCipheriv('aes-256-gcm', key, nonce, { authTagLength: TAG_LEN });
    cipher.setAAD(aad);
    return Buffer.concat([nonce, cipher.update(plain), cipher.final(), cipher.getAuthTag()]);
}

/** What a sealed message holds ; throws when it was not sealed with this key and this additional data, or was changed. */
export function open(key: Buffer, aad: Uint8Array, sealed: Uint8Array): Buffer {
    const bytes = Buffer.from(sealed);
    if (bytes.length < NONCE_LEN + TAG_LEN) throw new Error('the message is too short');
    const decipher = crypto.createDecipheriv('aes-256-gcm', key, bytes.subarray(0, NONCE_LEN), { authTagLength: TAG_LEN });
    decipher.setAAD(aad);
    decipher.setAuthTag(bytes.subarray(bytes.length - TAG_LEN));
    return Buffer.concat([decipher.update(bytes.subarray(NONCE_LEN, bytes.length - TAG_LEN)), decipher.final()]);
}

/** The value of the session the proofs are bound to (`SessionKey::exported` of the server). */
export function exportedOf(key: Buffer): Buffer {
    return crypto.createHmac('sha256', key).update(EXPORT_LABEL).digest();
}

/** A proof of the sync token for a session : HMAC-SHA256(sync token, label | value of the session), Base64 of URLs. */
export function proofOf(syncToken: string, label: string, exported: Buffer): string {
    return crypto.createHmac('sha256', syncToken).update(Buffer.concat([Buffer.from(label), exported])).digest('base64url');
}

/** Whether a proof is the expected one, in a time which does not tell where they differ. */
export function isSameProof(given: unknown, expected: string): boolean {
    if (typeof given !== 'string' || !expected) return false;
    const a = Buffer.from(given);
    const b = Buffer.from(expected);
    return a.length === b.length && crypto.timingSafeEqual(a, b);
}

/** Where the session starts : the address of the web socket for HTTP (`wss` → `https`), its path kept. */
export function handshakeUrlOf(webSocketURL: string): string {
    const url = new URL(webSocketURL);
    if (url.protocol === 'wss:') url.protocol = 'https:';
    else if (url.protocol === 'ws:') url.protocol = 'http:';
    url.search = '';
    url.hash = '';
    return url.toString().replace(/\/+$/, '') + HANDSHAKE_PATH;
}

/** Starts a session with the server : the public keys are exchanged, the server answers its ticket. */
export async function startSession(webSocketURL: string, fetchImpl: typeof fetch = fetch): Promise<ISecureSession> {
    const pair = newKeyPair();
    const address = handshakeUrlOf(webSocketURL);
    let response: Response;
    try {
        response = await fetchImpl(address, {
            method: 'POST',
            headers: { 'content-type': 'application/json' },
            body: JSON.stringify({
                v: VERSION,
                key: pair.publicKey.toString('base64url'),
            }),
            cache: 'no-store',
        });
    } catch (e) {
        throw new Error(`${address} could not be reached (${e?.cause?.code || e?.message || e})`);
    }
    const answer: any = await response.json().catch(() => null);
    const data = answer?.data;
    if (!response.ok || !data?.key || !data?.ticket) {
        const said = answer?.errors?.[0]?.message || `HTTP ${response.status}`;
        throw new Error(`the encrypted channel could not be started at ${address} (${said})`);
    }
    const key = pair.agree(Buffer.from(data.key, 'base64url'));
    return {
        key,
        ticket: data.ticket,
        exported: exportedOf(key),
    };
}

/** The address of the socket inside the channel : the ticket of the session, and the query string sealed. */
export function secureAddressOf(webSocketURL: string, session: ISecureSession, query: string): string {
    const sealed = seal(session.key, AAD_WS_QUERY, Buffer.from(query));
    return `${webSocketURL}${webSocketURL.includes('?') ? '&' : '?'}amsc=${encodeURIComponent(session.ticket)}&q=${sealed.toString('base64url')}`;
}

/**
 * The messages of one socket : each direction counts its messages, and the count is part of what seals them, so none
 * is taken out of its order or twice.
 */
export class WsSealing {
    private sent = 0;
    private received = 0;

    constructor(private readonly key: Buffer) {
    }

    /** A text for the server, sealed. */
    seal(text: string): Buffer {
        return seal(this.key, Buffer.from(`am-sc1 ws c2s ${this.sent++}`), Buffer.from(text));
    }

    /** A message of the server, opened. A text frame is no message of the channel. */
    open(message: ArrayBuffer | ArrayBufferView | string): string {
        if (typeof message === 'string') throw new Error('a message in the clear inside the encrypted channel');
        const bytes = ArrayBuffer.isView(message) ? Buffer.from(message.buffer, message.byteOffset, message.byteLength) : Buffer.from(message);
        const plain = open(this.key, Buffer.from(`am-sc1 ws s2c ${this.received}`), bytes);
        this.received++;
        return plain.toString('utf8');
    }
}
