import { Injectable } from '@angular/core';
import { environment } from '../../../src/environments/environment';
import * as sc from './secure-crypto';

declare let axios: any;

/**
 * The encrypted channel between the admin panel and the backend (am-sc1, `crates/am-server/src/secure.rs` of
 * the server). Every request of the panel to its backend goes sealed to `/api/secure/request` : its method,
 * path, headers and body, encrypted with the key of a session the browser and the server agreed on (ECDH), and its
 * answer comes back sealed the same way. Nothing the panel was built with opens it : the panel carries no secret.
 *
 * A session lasts 12 hours; the server keeps nothing (its ticket goes with every request). A request refused because
 * the session is over or unknown, or because the clocks drifted, is sent once more in a new session.
 */

/** A request for the backend, before it is sealed. */
export interface ISecureRequest {
    method: string;
    /** The whole URL : the address of the backend, the path and the query. */
    url: string;
    /** The headers, names in lower case. */
    headers: Record<string, string>;
    body?: Uint8Array | null;
}

/** The answer, opened. */
export interface ISecureResponse {
    status: number;
    statusText: string;
    /** The headers, names in lower case. */
    headers: Record<string, string>;
    body: Uint8Array;
}

/** What an axios call of the page of API testing gives : the fields that page reads. */
export interface ISecureAxiosResponse {
    data: any;
    status: number;
    statusText: string;
    headers: Record<string, string>;
    config: any;
}

interface ISession {
    key: sc.ISealKey;
    ticket: string;
    /** What to add to the clock of the browser to have the one of the server. */
    offsetMs: number;
    /** When a new session is started before the server would refuse this one. */
    renewAt: number;
    /**
     * How many requests the session sent. Each says its place among them (`c`, from 1 on) : the server takes a
     * place of a session once, so a request which was caught on its way is not taken a second time.
     */
    sent: number;
}

const HANDSHAKE_PATH = '/api/secure/handshake';
const REQUEST_PATH = '/api/secure/request';
const VERSION = 1;
const TICKET_HEADER = 'x-am-secure';
const ERROR_HEADER = 'x-am-secure-error';
/** The close code of a web socket whose session is over (`SESSION_OVER` of the server). */
export const WS_SESSION_OVER = 4001;

const encoder = new TextEncoder();
const decoder = new TextDecoder();
const AAD_REQUEST = encoder.encode('am-sc1 request');
const AAD_RESPONSE = encoder.encode('am-sc1 response');
const AAD_WS_QUERY = encoder.encode('am-sc1 ws query');

const STATUS_TEXTS: Record<number, string> = {
    200: 'OK',
    201: 'Created',
    204: 'No Content',
    304: 'Not Modified',
    400: 'Bad Request',
    401: 'Unauthorized',
    403: 'Forbidden',
    404: 'Not Found',
    405: 'Method Not Allowed',
    409: 'Conflict',
    413: 'Payload Too Large',
    415: 'Unsupported Media Type',
    422: 'Unprocessable Entity',
    429: 'Too Many Requests',
    500: 'Internal Server Error',
    501: 'Not Implemented',
    502: 'Bad Gateway',
    503: 'Service Unavailable',
    504: 'Gateway Timeout',
};

/** The name the window of the panel gives `SecureChannelCS.fetch` under, for the pages which are no Angular code. */
export const FETCH_BRIDGE = '__amSecureFetch';

/** The options of `fetch`. */
type TFetchInit = Parameters<typeof fetch>[1];

@Injectable({ providedIn: 'root' })
export class SecureChannelCS {
    private current: Promise<ISession> | null = null;

    constructor() {
        // The iframes of the panel (the code editors, the table viewer of API Testing) are of its origin : they find
        // it on the window of the panel.
        (<any>window)[FETCH_BRIDGE] = (input: string, init?: TFetchInit) => this.fetch(input, init);
    }

    /** The address of the backend, without a slash at its end. */
    private get base(): string {
        return (environment.BE_HOST_PORT || '').replace(/\/+$/, '');
    }

    /** The path and the query of a URL of the backend; `null` for a URL of anything else, and for the channel itself. */
    pathOf(url: string): string | null {
        const base = this.base;
        if (!base || !url.startsWith(base)) return null;
        const rest = url.slice(base.length);
        if (rest !== '' && rest[0] !== '/' && rest[0] !== '?') return null; // another port which starts the same
        const path = rest[0] === '/' ? rest : '/' + rest;
        if (path === '/api/secure' || path.startsWith('/api/secure/') || path.startsWith('/api/secure?')) return null;
        return path;
    }

    /** Whether a request goes inside the channel : every request for the backend. */
    isBackendUrl(url: string): boolean {
        return this.pathOf(url) !== null;
    }

    /** The session, started once for every request which needs it at the same time. */
    private session(): Promise<ISession> {
        if (!this.current) {
            const started = this.start();
            this.current = started;
            // A session which could not be started is not kept : the next request tries again.
            started.catch(() => {
                if (this.current === started) this.current = null;
            });
            started.then(session => setTimeout(() => {
                if (this.current === started) this.current = null;
            }, Math.max(0, session.renewAt - Date.now())), () => undefined);
        }
        return this.current;
    }

    /** Forgets a session the server refused, unless a new one was started already. */
    private drop(session: Promise<ISession>) {
        if (this.current === session) this.current = null;
    }

    /** Forgets the session : a web socket was told it is over. */
    dropSession() {
        this.current = null;
    }

    private async start(): Promise<ISession> {
        const pair = await sc.newKeyPair();
        const response = await fetch(this.base + HANDSHAKE_PATH, {
            method: 'POST',
            headers: { 'content-type': 'application/json' },
            body: JSON.stringify({
                v: VERSION,
                key: sc.toBase64Url(pair.publicKey),
            }),
            cache: 'no-store',
        });
        const answer = await response.json().catch(() => null);
        const data = answer?.data;
        if (!response.ok || !data?.key || !data?.ticket) {
            throw new Error(answer?.errors?.[0]?.message || `The encrypted session could not be started (HTTP ${response.status}).`);
        }
        const key = await pair.agree(sc.fromBase64Url(data.key));
        const offsetMs = typeof data.now === 'number' ? data.now - Date.now() : 0;
        const lifetime = Math.max(60, (Number(data.expiresIn) || 0) - 300);
        return {
            key,
            ticket: data.ticket,
            offsetMs,
            renewAt: Date.now() + lifetime * 1000,
            sent: 0,
        };
    }

    /** Sends a request inside the channel and gives its answer. A request the channel refuses is answered in the clear. */
    async send(request: ISecureRequest): Promise<ISecureResponse> {
        const path = this.pathOf(request.url);
        if (path === null) throw new Error(`${request.url} is no URL of the backend.`);
        for (let attempt = 0; ; attempt++) {
            const pending = this.session();
            const session = await pending;
            const head = encoder.encode(JSON.stringify({
                m: request.method.toUpperCase(),
                u: path,
                h: request.headers,
                t: Date.now() + session.offsetMs,
                // The place of the request in its session. A server of before the places reads the random bytes.
                c: ++session.sent,
                n: sc.toBase64Url(sc.randomBytes(16)),
                z: sc.canGunzip() ? 1 : 0,
            }));
            const length = new Uint8Array(4);
            new DataView(length.buffer).setUint32(0, head.length);
            const sealed = await session.key.seal(AAD_REQUEST, sc.concat(length, head, request.body || new Uint8Array(0)));
            const response = await fetch(this.base + REQUEST_PATH, {
                method: 'POST',
                headers: {
                    'content-type': 'application/octet-stream',
                    [TICKET_HEADER]: session.ticket,
                },
                body: sealed,
                cache: 'no-store',
            });
            const problem = response.headers.get(ERROR_HEADER);
            if (problem && attempt === 0 && (problem === 'session' || problem === 'clock')) {
                this.drop(pending);
                continue;
            }
            const bytes = new Uint8Array(await response.arrayBuffer());
            if (problem || !response.ok) {
                // What the channel itself refused, or what is not the channel (a proxy) : as it came.
                return {
                    status: response.status,
                    statusText: response.statusText,
                    headers: headersOf(response.headers),
                    body: bytes,
                };
            }
            const opened = await session.key.open(sc.concat(AAD_RESPONSE, sealed.subarray(0, sc.NONCE_LEN)), bytes);
            const view = new DataView(opened.buffer, opened.byteOffset, opened.byteLength);
            const headLength = view.getUint32(0);
            const inner = JSON.parse(decoder.decode(opened.subarray(4, 4 + headLength)));
            let body = opened.subarray(4 + headLength);
            if (inner.z === 1) body = await sc.gunzip(body);
            const status = Number(inner.s) || 0;
            return {
                status,
                statusText: STATUS_TEXTS[status] || '',
                headers: inner.h || {},
                body,
            };
        }
    }

    /**
     * What `axios(options)` gives, for the page of API testing (axios 0.19) : the request sent inside the channel,
     * the answer as axios hands it over, whatever its status (axios throws for one which is no success, with this as
     * its `response`, and the page reads that).
     */
    async axios(options: any): Promise<ISecureAxiosResponse> {
        const url = typeof axios?.getUri === 'function'
            ? axios.getUri({
                url: options.url,
                params: options.params,
            })
            : options.url;
        const method = String(options.method || 'get').toUpperCase();
        const headers: Record<string, string> = {};
        for (const [name, value] of Object.entries(options.headers || {})) {
            if (value === undefined || value === null) continue;
            headers[name.toLowerCase()] = String(value);
        }
        let body: Uint8Array | null = null;
        const data = options.data;
        if (method !== 'GET' && method !== 'HEAD' && data !== undefined && data !== null) {
            if (data instanceof FormData) {
                // The browser writes the parts and their boundary, as it does for axios.
                const form = new Response(data);
                headers['content-type'] = form.headers.get('content-type') || 'multipart/form-data';
                body = new Uint8Array(await form.arrayBuffer());
            } else if (typeof data === 'string') {
                body = encoder.encode(data);
            } else if (data instanceof Blob) {
                body = new Uint8Array(await data.arrayBuffer());
            } else {
                body = encoder.encode(JSON.stringify(data));
                if (!headers['content-type']) headers['content-type'] = 'application/json;charset=utf-8';
            }
        }
        const response = await this.send({
            method,
            url,
            headers,
            body,
        });
        let answer: any;
        if (options.responseType === 'blob') {
            answer = new Blob([response.body], { type: response.headers['content-type'] || '' });
        } else if (options.responseType === 'arraybuffer') {
            answer = response.body.slice().buffer;
        } else if (String(response.headers['content-disposition'] || '').toLowerCase().startsWith('attachment')
            || /^(image\/|application\/(octet-stream|binary|x-binary|x-octet-stream))/i.test(response.headers['content-type'] || '')) {
            // A file or an image : its bytes as they came, a text decoding would break a file which is no text.
            answer = new Blob([response.body], { type: response.headers['content-type'] || '' });
        } else {
            answer = decoder.decode(response.body);
            try {
                answer = JSON.parse(answer);
            } catch (e) {
                // a text which is no JSON stays a text, as axios leaves it.
            }
        }
        return {
            data: answer,
            status: response.status,
            statusText: response.statusText,
            headers: response.headers,
            config: options,
        };
    }

    /**
     * `fetch` for the pages of the panel which are no Angular code : a request for the backend goes inside the
     * channel and its answer comes back as a `Response`, anything else is left to `fetch`.
     */
    async fetch(input: string, init?: TFetchInit): Promise<Response> {
        if (!this.isBackendUrl(input)) return fetch(input, init);
        const method = (init?.method || 'GET').toUpperCase();
        const headers: Record<string, string> = {};
        new Headers(init?.headers || {}).forEach((value, name) => {
            headers[name.toLowerCase()] = value;
        });
        let body: Uint8Array | null = null;
        if (init?.body !== undefined && init?.body !== null) {
            // The bytes and the type the browser would have sent, whatever the body is (text, FormData, Blob ...).
            const request = new Request(input, {
                method,
                headers: init.headers,
                body: init.body,
            });
            body = new Uint8Array(await request.arrayBuffer());
            const type = request.headers.get('content-type');
            if (!headers['content-type'] && type) headers['content-type'] = type;
        }
        const answer = await this.send({
            method,
            url: input,
            headers,
            body,
        });
        // What a Response can not be made with is what fetch fails on.
        if (answer.status < 200 || answer.status > 599) throw new TypeError('Failed to fetch');
        const empty = answer.status === 204 || answer.status === 205 || answer.status === 304;
        return new Response(empty ? null : answer.body, {
            status: answer.status,
            statusText: answer.statusText,
            headers: answer.headers,
        });
    }

    /**
     * The address a tab of the panel connects its web socket to inside the channel (`?amsc=<ticket>&q=<its query,
     * sealed>`), and what seals and opens its messages.
     */
    async webSocket(address: string, query: string): Promise<{ url: string; sealing: WsSealing }> {
        const session = await this.session();
        const sealedQuery = await session.key.seal(AAD_WS_QUERY, encoder.encode(query));
        const url = `${address}${address.includes('?') ? '&' : '?'}amsc=${encodeURIComponent(session.ticket)}&q=${sc.toBase64Url(sealedQuery)}`;
        return {
            url,
            sealing: new WsSealing(session.key),
        };
    }
}

/**
 * The messages of one web socket : each direction counts its messages, and the count is part of what seals them,
 * so none is taken out of its order or twice. Messages are sealed and opened one after the other.
 */
export class WsSealing {
    private sent = 0;
    private received = 0;
    private sending: Promise<unknown> = Promise.resolve();
    private receiving: Promise<unknown> = Promise.resolve();

    constructor(private readonly key: sc.ISealKey) {
    }

    /** A text for the server, sealed : in the order of the calls. */
    seal(text: string): Promise<Uint8Array> {
        const sealed = this.sending.then(() => this.key.seal(encoder.encode(`am-sc1 ws c2s ${this.sent++}`), encoder.encode(text)));
        this.sending = sealed.catch(() => undefined);
        return sealed;
    }

    /** A message of the server, opened : in the order they came. */
    open(message: ArrayBuffer): Promise<string> {
        const opened = this.receiving.then(async () => {
            const plain = await this.key.open(encoder.encode(`am-sc1 ws s2c ${this.received}`), new Uint8Array(message));
            this.received++;
            return decoder.decode(plain);
        });
        this.receiving = opened.catch(() => undefined);
        return opened;
    }
}

/** The headers of a response of fetch, names in lower case. */
function headersOf(headers: Headers): Record<string, string> {
    const out: Record<string, string> = {};
    headers.forEach((value, name) => {
        out[name.toLowerCase()] = value;
    });
    return out;
}
