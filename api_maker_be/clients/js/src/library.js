// The engine of the app's project folder, inside this process (Node.js, Bun, Deno) : the library of the engine
// (libam_engine), reached through its addon (am_engine.node), without the network. Every request of supabase-js, every
// call of g and every socket of Realtime of the local engine goes through here : no HTTP between the app and its
// engine.
//
// Where the files are : AM_ENGINE_LIBRARY names the library (else the one next to AM_ENGINE_PATH, else the one of the
// engine package of this machine), AM_ENGINE_ADDON the addon (else the one next to the library).
import { existsSync } from 'node:fs'
import { STATUS_CODES } from 'node:http'
import { createRequire } from 'node:module'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { ENGINE_PACKAGE } from './names.js'

const require = createRequire(import.meta.url)

/** The file of the library of the engine on this system. */
export const LIBRARY_FILE =
    process.platform === 'win32' ? 'am_engine.dll' : process.platform === 'darwin' ? 'libam_engine.dylib' : 'libam_engine.so'
/** The file of the addon. */
export const ADDON_FILE = 'am_engine.node'

/** How long the end of the app waits while its engine finishes what its requests left behind. */
const STOP_PATIENCE = 5000

// What the library writes (crates/am-library/src/wire.rs) : a body in pieces, the kinds of the pieces.
const STREAMED = 1
const END = 0
const DATA = 1
const BINARY = 2

/** The folder npm installed a package in, from here or from the app's folder : `null` when it is not there. */
function folderOf(name, cwd) {
    for (const from of [path.dirname(fileURLToPath(import.meta.url)), cwd]) {
        try {
            return path.dirname(require.resolve(`${name}/package.json`, { paths: [from] }))
        } catch {
            // Not from there.
        }
    }
    return null
}

/**
 * The library of the engine : AM_ENGINE_LIBRARY, else next to AM_ENGINE_PATH, else in the package of the engine for
 * this machine (`<engine package>-<platform>-<arch>`, which npm installs with the engine package).
 * @returns {string}
 */
export function libraryPath(env = process.env, cwd = process.cwd()) {
    if (env.AM_ENGINE_LIBRARY) {
        const named = path.resolve(env.AM_ENGINE_LIBRARY)
        if (!existsSync(named)) throw new Error(`AM_ENGINE_LIBRARY names ${named}, which is not there : the file of the API Maker engine library (${LIBRARY_FILE}).`)
        return named
    }
    const places = []
    if (env.AM_ENGINE_PATH) places.push(path.join(path.dirname(path.resolve(env.AM_ENGINE_PATH)), LIBRARY_FILE))
    const platform = folderOf(`${ENGINE_PACKAGE}-${process.platform}-${process.arch}`, cwd)
    if (platform) places.push(path.join(platform, LIBRARY_FILE))
    const found = places.find(place => existsSync(place))
    if (found) return found
    throw new Error(
        `The API Maker engine library (${LIBRARY_FILE}) is not found : npm install ${ENGINE_PACKAGE} ` +
            '(or set AM_ENGINE_LIBRARY to the file of the library).',
    )
}

/** The addon : AM_ENGINE_ADDON, else next to the library. */
export function addonPath(library, env = process.env) {
    return env.AM_ENGINE_ADDON ? path.resolve(env.AM_ENGINE_ADDON) : path.join(path.dirname(library), ADDON_FILE)
}

// ───────────────────────────────────────────── the addon, once per process

/**
 * What this file keeps, on the global object. A bundler puts this file into an app several times (Next.js : one copy for the
 * middleware, one for the pages) while the addon and its engines are one : every copy finds what the first one opened, and an
 * answer reaches the call which waits for it.
 */
const kept = (globalThis[Symbol.for('apimaker.dev/client/engines')] ??= {
    addon: null,
    /** The number the addon knows `settle` by. */
    listener: undefined,
    /** The calls which wait for their answer, by their numbers. */
    pending: new Map(),
    nextId: 1,
    /** A timer which keeps the event loop alive while answers are awaited, and only then. */
    keeper: null,
    /** The engines of this process, by their folder. */
    engines: new Map(),
    stopsAtExit: false,
})
const { pending, engines } = kept

/** Hands an answer to what waits for it : on the thread of JavaScript, through the addon. */
function settle(id, answer) {
    const waiting = pending.get(id)
    if (!waiting) return
    pending.delete(id)
    if (pending.size === 0) kept.keeper.unref()
    waiting(answer)
}

/** The addon, loaded with the library the first time. */
function loaded(env) {
    if (kept.addon) return kept.addon
    const library = libraryPath(env)
    const file = addonPath(library, env)
    if (!existsSync(file)) throw new Error(`The addon of the API Maker engine (${ADDON_FILE}) is not next to ${library} : set AM_ENGINE_ADDON.`)
    const module = { exports: {} }
    process.dlopen(module, file)
    const found = module.exports
    found.load(library)
    kept.listener = found.listen(settle)
    kept.keeper = setInterval(() => {}, 0x7fffffff)
    kept.keeper.unref()
    kept.addon = found
    return found
}

/** Sends something which is answered later, with a number of its own : the promise of its answer (a Buffer). */
function asked(send) {
    const id = kept.nextId++
    return new Promise((resolve, reject) => {
        pending.set(id, resolve)
        if (pending.size === 1) kept.keeper.ref()
        let sent = false
        try {
            sent = send(id, kept.listener)
        } catch (error) {
            pending.delete(id)
            if (pending.size === 0) kept.keeper.unref()
            reject(error)
            return
        }
        if (!sent) {
            pending.delete(id)
            if (pending.size === 0) kept.keeper.unref()
            reject(new Error('The API Maker engine of this process could not be asked.'))
        }
    })
}

// ───────────────────────────────────────────── what crosses : requests, answers, pieces

/** The head of a request, as the library reads it : the method, the target, the headers ; lengths little-endian. */
export function writeHead(method, target, headers) {
    let size = 12 + Buffer.byteLength(method) + Buffer.byteLength(target)
    for (const [name, value] of headers) size += 8 + Buffer.byteLength(name) + Buffer.byteLength(value)
    const head = Buffer.allocUnsafe(size)
    let at = 0
    const text = written => {
        const length = head.write(written, at + 4, 'utf8')
        head.writeUInt32LE(length, at)
        at += 4 + length
    }
    text(method)
    text(target)
    head.writeUInt32LE(headers.length, at)
    at += 4
    for (const [name, value] of headers) {
        text(name)
        text(value)
    }
    return head
}

/** An answer of the library : its status, its headers, the stream of its body when it comes in pieces, its body. */
export function readAnswer(answer) {
    const status = answer.readUInt16LE(0)
    const flags = answer.readUInt16LE(2)
    let at = 4
    const count = answer.readUInt32LE(at)
    at += 4
    const headers = []
    for (let index = 0; index < count; index++) {
        const nameLength = answer.readUInt32LE(at)
        const name = answer.toString('utf8', at + 4, at + 4 + nameLength)
        at += 4 + nameLength
        const valueLength = answer.readUInt32LE(at)
        const value = answer.toString('utf8', at + 4, at + 4 + valueLength)
        at += 4 + valueLength
        headers.push([name, value])
    }
    let stream = null
    if (flags & STREAMED) {
        stream = Number(answer.readBigUInt64LE(at))
        at += 8
    }
    return { status, headers, stream, body: answer.subarray(at) }
}

/** The headers of fetch, of any form, as pairs. */
function pairsOf(headers) {
    if (!headers) return []
    if (headers instanceof Headers) return [...headers]
    if (Array.isArray(headers)) return headers.map(([name, value]) => [String(name), String(value)])
    return Object.entries(headers)
        .filter(([, value]) => value !== undefined && value !== null)
        .map(([name, value]) => [name, String(value)])
}

/** The bytes of a body of fetch, and the type it brings when the request names none (a form, a Blob). */
async function bodyOf(body) {
    if (body === undefined || body === null) return { bytes: null, type: null }
    if (typeof body === 'string') return { bytes: Buffer.from(body), type: 'text/plain;charset=UTF-8' }
    if (Buffer.isBuffer(body)) return { bytes: body, type: null }
    if (ArrayBuffer.isView(body)) return { bytes: Buffer.from(body.buffer, body.byteOffset, body.byteLength), type: null }
    if (body instanceof ArrayBuffer) return { bytes: Buffer.from(body), type: null }
    // A Blob, a form, a stream, parameters of a URL : what fetch makes of them.
    const made = new Response(body)
    return { bytes: Buffer.from(await made.arrayBuffer()), type: made.headers.get('content-type') }
}

/** What a request aborted by its signal rejects with. */
function abortedBy(signal) {
    return signal.reason ?? new DOMException('This operation was aborted', 'AbortError')
}

/** The header the engine says other words than the usual ones in, beside a status. */
const STATUS_TEXT = 'x-am-status-text'

/** The statuses of fetch whose answer has no body. */
const NO_BODY = new Set([101, 103, 204, 205, 304])

// ───────────────────────────────────────────── the engine of a folder

/**
 * The engine of a project folder in this process : opened the first time, the same one after. `listen` opens the
 * ports of the project too (its APIs for browsers, the admin panel) : one process of a machine may.
 * @returns {InProcessEngine}
 */
export function engineOf(folder, { listen = false, log = 'file', env = process.env } = {}) {
    const known = engines.get(folder)
    if (known) {
        if (known.listen !== listen) {
            throw new Error(`The API Maker engine of ${folder} runs in this process ${known.listen ? 'with' : 'without'} its ports : open it the same way.`)
        }
        return known
    }
    const engine = new InProcessEngine(loaded(env), folder, listen, log)
    engines.set(folder, engine)
    if (!kept.stopsAtExit) {
        kept.stopsAtExit = true
        // The engines finish what their requests left behind as the app ends (the thread of JavaScript waits, briefly) :
        // the locks of their schedulers and of Realtime go at once, their sandboxes are removed.
        const closeAll = () => {
            for (const open of engines.values()) open.close(STOP_PATIENCE)
        }
        process.once('exit', closeAll)
        // Ended by a signal the app does not listen to (Ctrl+C, a service manager) : Node.js would end without 'exit'.
        // The engines are closed, then the signal does what it does. An app which listens to it ends its own way.
        for (const signal of ['SIGINT', 'SIGTERM']) {
            const ending = () => {
                if (process.listenerCount(signal) > 1) return
                closeAll()
                process.removeListener(signal, ending)
                process.kill(process.pid, signal)
            }
            process.on(signal, ending)
        }
    }
    return engine
}

/** The engine of a project folder, in this process. */
export class InProcessEngine {
    constructor(found, folder, listen, log) {
        this.addon = found
        this.folder = folder
        this.listen = listen
        this.id = found.open(JSON.stringify({ project: folder, listen, log }))
        this.described = null
        /** `fetch`, for supabase-js (`global.fetch`) : every request to this engine, whatever its address. */
        this.fetch = this.fetch.bind(this)
        this.WebSocket = webSocketOf(this)
    }

    /** Waits until the engine answers (at most `millis`) : `true` once it does ; rejects with why it could not start. */
    ready(millis = 300000) {
        return this.addon.ready(this.id, millis)
    }

    /** What the engine says of itself : its project, its keys, `api` (where it answers). */
    describe() {
        if (!this.described) {
            this.described = this.addon.describe(this.id).then(JSON.parse)
            this.described.catch(() => {
                this.described = null
            })
        }
        return this.described
    }

    /** A request : its answer, as the library writes it, read. */
    async request(method, target, headers, body) {
        const head = writeHead(method, target, headers)
        return readAnswer(await asked((id, listener) => this.addon.fetch(this.id, head, body, id, listener)))
    }

    /** A call of g.sys : `args` the list of its arguments as JSON ; the answer read (`stream` for rows in pieces). */
    async sys(call, args, tagged) {
        return readAnswer(await asked((id, listener) => this.addon.sys(this.id, call, args, tagged, id, listener)))
    }

    /** The next piece of a stream or of a socket : `{ kind, data }`, `kind` END once there is none. */
    async next(stream) {
        const piece = await asked((id, listener) => this.addon.next(stream, id, listener))
        return { kind: piece[0], data: piece.subarray(1) }
    }

    /** Lets a stream go before its end, or closes a socket : a piece which is awaited comes at once, as END. */
    drop(stream) {
        this.addon.dropStream(stream)
    }

    /** Opens a socket of Realtime : `101` and its stream, or why it was refused. */
    async socket(target, headers = []) {
        const head = writeHead('GET', target, headers)
        return readAnswer(await asked((id, listener) => this.addon.socket(this.id, head, id, listener)))
    }

    /** Says a message on a socket : `false` once it is closed. */
    send(socket, binary, data) {
        return this.addon.send(socket, binary, data)
    }

    /** `fetch` of the engine : the address of the URL is not looked at, its path and query are the engine's. */
    async fetch(input, init) {
        let url
        let method
        let headers
        let body
        let signal
        if (typeof input === 'string' || input instanceof URL) {
            url = new URL(String(input))
            method = (init?.method ?? 'GET').toUpperCase()
            headers = pairsOf(init?.headers)
            body = init?.body
            signal = init?.signal
        } else {
            const request = init ? new Request(input, init) : input
            url = new URL(request.url)
            method = request.method
            headers = pairsOf(request.headers)
            body = request.body ? await request.arrayBuffer() : undefined
            signal = request.signal
        }
        if (signal?.aborted) throw abortedBy(signal)
        const { bytes, type } = await bodyOf(body)
        if (type && !headers.some(([name]) => name.toLowerCase() === 'content-type')) headers.push(['content-type', type])
        const answering = this.request(method, url.pathname + url.search, headers, bytes)
        const answer = signal ? await raced(answering, signal, this) : await answering
        return responseOf(this, answer, url)
    }

    /** Closes this open of the engine : the last one stops it, waiting at most `millis`. */
    close(millis = STOP_PATIENCE) {
        if (engines.get(this.folder) === this) engines.delete(this.folder)
        this.addon.close(this.id, millis)
    }
}

/** An answer awaited until its signal aborts : one which comes later lets its stream go. */
function raced(answering, signal, engine) {
    return new Promise((resolve, reject) => {
        const aborted = () => {
            answering.then(answer => answer.stream !== null && engine.drop(answer.stream), () => {})
            reject(abortedBy(signal))
        }
        // Aborted while the body was read : the event went already.
        if (signal.aborted) {
            aborted()
            return
        }
        signal.addEventListener('abort', aborted, { once: true })
        answering.then(
            answer => {
                signal.removeEventListener('abort', aborted)
                resolve(answer)
            },
            error => {
                signal.removeEventListener('abort', aborted)
                reject(error)
            },
        )
    })
}

/** The body which comes in pieces, read as the app reads it : nothing ahead. */
function bodyStream(engine, stream) {
    return new ReadableStream(
        {
            async pull(controller) {
                const { kind, data } = await engine.next(stream)
                if (kind === DATA || kind === BINARY) controller.enqueue(new Uint8Array(data.buffer, data.byteOffset, data.byteLength))
                else if (kind === END) controller.close()
                else controller.error(new Error(data.toString('utf8')))
            },
            cancel() {
                engine.drop(stream)
            },
        },
        { highWaterMark: 0 },
    )
}

/** The Response of fetch for an answer of the engine. */
function responseOf(engine, answer, url) {
    let body = null
    if (answer.stream !== null) body = bodyStream(engine, answer.stream)
    else if (!NO_BODY.has(answer.status) && answer.body.length > 0) body = answer.body
    // What a server says beside the status (`404 Not Found`) : postgrest-js hands it on as `statusText`.
    const [, words = STATUS_CODES[answer.status] ?? ''] = answer.headers.find(([name]) => name === STATUS_TEXT) ?? []
    const headers = answer.headers.filter(([name]) => name !== STATUS_TEXT)
    const response = new Response(body, { status: answer.status, statusText: words, headers })
    Object.defineProperty(response, 'url', { value: url.href })
    return response
}

// ───────────────────────────────────────────── Realtime : a WebSocket of the engine

/**
 * The class of WebSocket of an engine, for realtime-js (`realtime.transport`) : what phoenix's socket uses of a
 * WebSocket (`onopen`, `onmessage`, `onclose`, `onerror`, `send`, `close`, `readyState`, `binaryType`,
 * `bufferedAmount`), its messages carried by the library.
 */
function webSocketOf(engine) {
    return class EngineWebSocket {
        static CONNECTING = 0
        static OPEN = 1
        static CLOSING = 2
        static CLOSED = 3

        constructor(url) {
            this.url = String(url)
            this.readyState = EngineWebSocket.CONNECTING
            this.binaryType = 'arraybuffer'
            this.bufferedAmount = 0
            this.protocol = ''
            this.extensions = ''
            this.onopen = null
            this.onmessage = null
            this.onclose = null
            this.onerror = null
            this.listeners = new Map()
            this.stream = null
            this.closing = { code: 1000, reason: '' }
            const target = new URL(this.url)
            engine.socket(target.pathname + target.search).then(
                answer => this.opened(answer),
                error => this.failed(1006, error?.message ?? String(error)),
            )
        }

        opened(answer) {
            if (answer.status !== 101) {
                this.failed(answer.status === 401 ? 4001 : 1006, answer.body.toString('utf8'))
                return
            }
            this.stream = answer.stream
            if (this.readyState !== EngineWebSocket.CONNECTING) {
                // Closed before it opened.
                engine.drop(this.stream)
                return
            }
            this.readyState = EngineWebSocket.OPEN
            this.emit('open', { type: 'open' })
            this.read()
        }

        failed(code, reason) {
            this.readyState = EngineWebSocket.CLOSED
            this.emit('error', { type: 'error', message: reason })
            this.emit('close', { type: 'close', code, reason, wasClean: false })
        }

        async read() {
            for (;;) {
                const { kind, data } = await engine.next(this.stream)
                if (kind === DATA) {
                    this.emit('message', { type: 'message', data: data.toString('utf8') })
                } else if (kind === BINARY) {
                    const bytes = data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength)
                    this.emit('message', { type: 'message', data: this.binaryType === 'blob' ? new Blob([bytes]) : bytes })
                } else {
                    this.readyState = EngineWebSocket.CLOSED
                    const { code, reason } = this.closing
                    this.emit('close', { type: 'close', code, reason, wasClean: kind === END })
                    return
                }
            }
        }

        send(data) {
            if (this.readyState !== EngineWebSocket.OPEN) throw new DOMException('The socket is not open', 'InvalidStateError')
            if (typeof data === 'string') {
                engine.send(this.stream, false, Buffer.from(data))
            } else {
                const bytes = ArrayBuffer.isView(data) ? Buffer.from(data.buffer, data.byteOffset, data.byteLength) : Buffer.from(data)
                engine.send(this.stream, true, bytes)
            }
        }

        close(code = 1000, reason = '') {
            if (this.readyState === EngineWebSocket.CLOSING || this.readyState === EngineWebSocket.CLOSED) return
            this.closing = { code, reason }
            const opened = this.readyState === EngineWebSocket.OPEN
            this.readyState = EngineWebSocket.CLOSING
            if (opened) engine.drop(this.stream)
            else {
                this.readyState = EngineWebSocket.CLOSED
                this.emit('close', { type: 'close', code, reason, wasClean: true })
            }
        }

        addEventListener(type, listener) {
            if (!this.listeners.has(type)) this.listeners.set(type, new Set())
            this.listeners.get(type).add(listener)
        }

        removeEventListener(type, listener) {
            this.listeners.get(type)?.delete(listener)
        }

        emit(type, event) {
            const handler = this[`on${type}`]
            if (typeof handler === 'function') handler.call(this, event)
            for (const listener of this.listeners.get(type) ?? []) listener.call(this, event)
        }
    }
}
