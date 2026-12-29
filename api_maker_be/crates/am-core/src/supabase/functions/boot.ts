// What runs an Edge Function (API Maker) : the engine starts one Deno for each function, in a sandbox or on its own machine,
// with a file which imports this one, then the function (see `worker.rs`). Here is what Supabase's runtime has and Deno has
// not (`EdgeRuntime`, `Supabase.ai`), and the way the requests come : the function serves with `Deno.serve`, `export default
// { fetch }`, the `serve` of the old standard library or a server of `node:http` (Express), and each of them is given the
// requests of the engine.
//
// The engine says who the function is on the first line of the standard input, and reads on the standard output where it
// listens. It answers the engine alone, on the machine or in the sandbox it runs in. It ends by itself when it has had
// nothing to do for a while, and when the engine goes : the engine holds its standard input.
//
// Nothing here is waited for at the top : the function's own module would start before it.

import { Server } from 'node:http'

interface Asked {
    /** What every request of the engine carries. */
    token: string
    /** The name of the function. */
    name: string
    /** How long it may have nothing to do, in milliseconds ; 0 : for ever. */
    idle: number
    /** The names of the environment the function has : its secrets. */
    env: string[]
    /** It runs in a sandbox : what the image of the sandbox has in its environment is for it too. */
    sandbox: boolean
}

type Handler = (request: Request, info: Deno.ServeHandlerInfo) => Response | Promise<Response>

const serve = Deno.serve
const upgradeWebSocket = Deno.upgradeWebSocket
const exit = Deno.exit
const env = Deno.env

// ---- Who this is ------------------------------------------------------------------------------------------------------

/** The next line of the engine, waited for here and now ; nothing once it is gone. */
function firstLine(): string | undefined {
    const pieces: number[] = []
    const letter = new Uint8Array(1)
    while (Deno.stdin.readSync(letter)) {
        if (letter[0] === 10) return new TextDecoder().decode(new Uint8Array(pieces))
        pieces.push(letter[0])
    }
}
const asked: Asked = JSON.parse(firstLine() ?? exit(0))
// Deno reads whose certificates it trusts at its first connection : now, before the names which say it go.
if (['DENO_CERT', 'DENO_TLS_CA_STORE', 'NODE_EXTRA_CA_CERTS'].some((name) => env.has(name))) Deno.createHttpClient({}).close()
// What Deno itself needed to start is not the function's ; the way to the Internet is, where a proxy is in between. On Windows
// the system reads three of them while the function runs : Winsock finds its providers under %SystemRoot% at the first socket
// (without it : os error 10106), and a temporary file goes into %TMP% or %TEMP%. They name folders of the machine, no secret.
const forWindows = (name: string) => Deno.build.os === 'windows' && /^(SystemRoot|TEMP|TMP)$/i.test(name)
// In a sandbox nothing of the server is there : `PATH` leads to the programs its Dockerfile installed. What is API Maker's and
// Deno's own goes there too.
const isOfSandbox = (name: string) => asked.sandbox && !/^(AM_|DENO_|NPM_CONFIG_|JSR_URL$|NODE_OPTIONS$|NODE_EXTRA_CA_CERTS$|IS_INSIDE_SANDBOX$)/i.test(name)
for (const name of Object.keys(env.toObject())) {
    if (!asked.env.includes(name) && !/^(https?|no|all)_proxy$/i.test(name) && !forWindows(name) && !isOfSandbox(name)) env.delete(name)
}

// ---- What Supabase's runtime has ----------------------------------------------------------------------------------------

/** The requests being answered, the sockets which are open, the tasks which go on after an answer. */
let busy = 0
let last = Date.now()
function working<T>(work: Promise<T>): Promise<T> {
    busy++
    const done = () => {
        busy--
        last = Date.now()
    }
    work.then(done, done)
    return work
}

const failed = (what: string, error: unknown) => console.error(`${asked.name} : ${what}`, error)

// ---- The models (`Supabase.ai`) : `gte-small` in a worker of the function (`ai.ts`), another one at a server the project names.

interface AiOptions {
    /** `gte-small` : the mean of the rows of the words (default), of the length 1 (default). */
    mean_pool?: boolean
    normalize?: boolean
    /** Another model : its answer as it is made, how long it may take in seconds (60), what the server speaks (`ollama`). */
    stream?: boolean
    timeout?: number
    mode?: 'ollama' | 'openaicompatible'
    signal?: AbortSignal
}
interface Embeddings {
    worker: Worker
    ready: Promise<void>
    waiting: Map<number, { found: (embedding: number[]) => void; failed: (error: Error) => void }>
    asked: number
}
let embeddings: Embeddings | undefined

/** The worker of `gte-small` : one for the function, whatever the sessions it makes. The first one ever fetches the model. */
function startedEmbeddings(): Embeddings {
    if (embeddings) return embeddings
    const waiting: Embeddings['waiting'] = new Map()
    const worker = new Worker(new URL('./ai.ts', import.meta.url), { type: 'module', name: 'gte-small' })
    const ready = new Promise<void>((is, isNot) => {
        worker.onmessage = ({ data }) => {
            if (data.ready) return is()
            const asker = waiting.get(data.id)
            waiting.delete(data.id)
            if ('error' in data) asker?.failed(new Error(data.error))
            else asker?.found(data.found)
        }
        worker.onerror = (event) => {
            event.preventDefault()
            const why = new Error(`The model gte-small is not ready : ${event.message}`)
            isNot(why)
            for (const asker of waiting.values()) asker.failed(why)
            // The next one who asks tries again.
            embeddings = undefined
        }
    })
    // (Said to who asks, not as a promise nobody waited for.)
    ready.catch(() => {})
    return embeddings = { worker, ready, waiting, asked: 0 }
}

async function embedded(text: string, options: AiOptions): Promise<number[]> {
    const started = startedEmbeddings()
    await started.ready
    const id = ++started.asked
    return await new Promise((found, failed) => {
        started.waiting.set(id, { found, failed })
        started.worker.postMessage({ id, text: String(text), meanPool: options.mean_pool ?? true, normalize: options.normalize ?? true })
    })
}

/** An answer of a model as it is made : a line of JSON each (Ollama), or an event each (OpenAI). */
async function* messagesOf(body: ReadableStream<Uint8Array>, isOllama: boolean) {
    // deno-lint-ignore no-explicit-any
    const read = (line: string): any => {
        const text = (isOllama ? line : line.startsWith('data:') ? line.slice(5) : '').trim()
        return text && text !== '[DONE]' ? JSON.parse(text) : undefined
    }
    let held = ''
    for await (const piece of body.pipeThrough(new TextDecoderStream() as unknown as ReadableWritablePair<string, Uint8Array>)) {
        const lines = (held + piece).split('\n')
        held = lines.pop()!
        for (const line of lines) {
            const message = read(line)
            if (!message) continue
            if (message.error) throw new Error(message.error.message ?? message.error)
            yield message
            if (isFinished(message, isOllama)) return
        }
    }
    const last = read(held)
    if (last) yield last
    if (!last || !isFinished(last, isOllama)) throw new Error('Did not receive done or success response in stream.')
}

/** Whether a message is the last one : of an answer which is whole. */
// deno-lint-ignore no-explicit-any
function isFinished(message: any, isOllama: boolean): boolean {
    if (isOllama) return message.done === true
    const reason = message.choices?.[0]?.finish_reason
    if (reason && reason !== 'stop') throw new Error('Expected a completed response.')
    return !!reason
}

class Session {
    #model: string
    constructor(model: string) {
        this.#model = model
        if (model === 'gte-small') startedEmbeddings()
    }

    async run(prompt: string | Record<string, unknown>, options: AiOptions = {}): Promise<unknown> {
        if (this.#model === 'gte-small') return await working(embedded(prompt as string, options))
        const host = env.get('AI_INFERENCE_API_HOST')
        if (!host) {
            throw new Error(
                `Supabase.ai.Session("${this.#model}") : no server has this model. Set the secret AI_INFERENCE_API_HOST to the address of an ` +
                    'Ollama, or of a server which answers as OpenAI. (gte-small needs none.)',
            )
        }
        const mode = options.mode ?? 'ollama'
        if (mode !== 'ollama' && mode !== 'openaicompatible') throw new TypeError(`invalid mode: ${mode}`)
        const [isOllama, stream] = [mode === 'ollama', options.stream ?? false]
        const within = AbortSignal.timeout((typeof options.timeout === 'number' ? options.timeout : 60) * 1000)
        const headers: Record<string, string> = { 'content-type': 'application/json' }
        const key = env.get('AI_INFERENCE_API_KEY')
        if (key) headers.authorization = `Bearer ${key}`
        const answer = await fetch(new URL(isOllama ? '/api/generate' : '/v1/chat/completions', host), {
            method: 'POST',
            headers,
            body: JSON.stringify({ model: this.#model, stream, ...(isOllama ? { prompt } : prompt as Record<string, unknown>) }),
            signal: options.signal instanceof AbortSignal ? AbortSignal.any([options.signal, within]) : within,
        })
        if (!answer.ok) throw new Error(`Failed to fetch inference API host. Status ${answer.status}: ${answer.statusText}`)
        if (stream) return messagesOf(answer.body!, isOllama)
        const whole = await answer.json()
        if (whole.error) throw new Error(whole.error.message ?? whole.error)
        if (!isFinished(whole, isOllama)) throw new Error('Expected a completed response.')
        return whole
    }
}
const ai = { Session }

Object.defineProperty(globalThis, 'EdgeRuntime', {
    value: {
        ai,
        /** A task which goes on after the answer : the function does not end before it. */
        waitUntil<T>(task: Promise<T>): Promise<T> {
            working(Promise.resolve(task)).catch((error) => failed('a task of EdgeRuntime.waitUntil failed :', error))
            return task
        },
    },
})
Object.defineProperty(globalThis, 'Supabase', { value: { ai } })

/** The end of the function : it hears why (`beforeunload`), as on Supabase. */
function end(reason: string): never {
    globalThis.dispatchEvent(new CustomEvent('beforeunload', { detail: { reason } }))
    return exit(0)
}

/** How the function ends whose own code threw before it served anything (`worker.rs`). */
const THREW = 70
/** Whether the module of the function was read to its end. */
let isLoaded = false

// An error nobody waits for does not take the other requests down.
globalThis.addEventListener('unhandledrejection', (event) => {
    event.preventDefault()
    failed('a promise nobody waited for failed :', event.reason)
    // (The module of the function is such a promise too : one which threw serves nothing, ever. Asked for again it says the same.)
    if (!isLoaded) import(Deno.mainModule).then(() => {}, (error) => error === event.reason && exit(THREW))
})
globalThis.addEventListener('error', (event) => {
    event.preventDefault()
    failed('an error nobody caught :', event.error ?? event.message)
})

// ---- How it is asked ----------------------------------------------------------------------------------------------------

/** The requests as Deno made them : a WebSocket is made of those. */
const raw = new WeakMap<Request, Request>()
let handler: Handler | undefined

const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } })

/** The request as the function sees it : at the address the caller used, without what the engine adds. */
function cleaned(request: Request): Request {
    const headers = new Headers()
    for (const [name, value] of request.headers) if (!name.startsWith('x-am-')) headers.append(name, value)
    const host = request.headers.get('x-am-host') ?? '127.0.0.1'
    headers.set('host', host)
    const { pathname, search } = new URL(request.url)
    const { method, signal } = request
    const clean = new Request(`http://${host}${pathname}${search}`, { method, headers, body: request.body, signal, redirect: 'manual' })
    raw.set(clean, request)
    return clean
}

async function answer(request: Request, info: Deno.ServeHandlerInfo): Promise<Response> {
    if (request.headers.get('x-am-function-token') !== asked.token) return json(403, { message: 'Not the engine' })
    // Whether it still answers at all : a function which never gives way answers nothing.
    if (request.headers.has('x-am-alive')) return new Response(null, { status: 204 })
    const { completed } = info as { completed?: Promise<void> }
    if (completed) working(completed).catch(() => {})
    const hostname = (request.headers.get('x-forwarded-for') ?? '127.0.0.1').split(',')[0].trim()
    const remoteAddr: Deno.NetAddr = { transport: 'tcp', hostname, port: 0 }
    try {
        const answered = await handler!(cleaned(request), { remoteAddr, completed } as Deno.ServeHandlerInfo)
        if (answered instanceof Response) return answered
        failed('it answered something which is no Response :', answered)
        return new Response('Bad Gateway', { status: 502 })
    } catch (error) {
        failed('its answer failed :', error)
        return new Response('Internal Server Error', { status: 500 })
    }
}

/** The function serves with this from now on : the engine is told where, the first time. */
function serves(found: Handler) {
    const first = !handler
    handler = found
    if (!first) return
    // (Long answers are packed for who takes them so, as Supabase's runtime does it.)
    serve({ hostname: '127.0.0.1', port: 0, automaticCompression: true, onListen: ({ port }) => console.log(`${asked.token} ${port}`) }, answer)
    last = Date.now()
    if (asked.idle) {
        Deno.unrefTimer(setInterval(() => busy === 0 && Date.now() - last > asked.idle && end('early_drop'), Math.min(asked.idle, 5_000)))
    }
}

/** What `Deno.serve` gives back : a server which is never told to stop. */
function server(addr: Deno.NetAddr) {
    const finished = new Promise<void>(() => {})
    const nothing = () => {}
    return { addr, finished, ref: nothing, unref: nothing, shutdown: async () => {}, [Symbol.asyncDispose]: async () => {} }
}

function servedByDeno(first: unknown, second?: unknown) {
    const options = (typeof first === 'object' && first ? first : typeof second === 'object' && second ? second : {}) as Deno.ServeTcpOptions & { handler?: Handler }
    const found = [first, second, options.handler].find((one) => typeof one === 'function') as Handler | undefined
    if (!found) throw new TypeError('Deno.serve needs a handler')
    const addr: Deno.NetAddr = { transport: 'tcp', hostname: options.hostname ?? '0.0.0.0', port: options.port ?? 8000 }
    const { onError } = options
    serves(onError ? async (request, info) => {
        try {
            return await found(request, info)
        } catch (error) {
            return await onError(error)
        }
    } : found)
    options.onListen?.(addr)
    return server(addr)
}

/** `Deno.listen` and `Deno.serveHttp`, which the `serve` of the old standard library (`std/http/server.ts`) is made of : each
 * request of the engine is a connection of it. */
function listen(options: { hostname?: string; port?: number } = {}) {
    type Connection = { request: Request; remoteAddr: Deno.Addr; localAddr: Deno.Addr; close(): void; respondWith(answer: Response | Promise<Response>): Promise<void> }
    const waiting: Connection[] = []
    const takers: ((connection: Connection) => void)[] = []
    serves((request, { remoteAddr }) => new Promise((resolve, reject) => {
        const connection = { request, remoteAddr, localAddr: addr, close() {}, respondWith: (answer: Response | Promise<Response>) => Promise.resolve(answer).then(resolve, reject) }
        const taker = takers.shift()
        if (taker) taker(connection)
        else waiting.push(connection)
    }))
    const addr: Deno.NetAddr = { transport: 'tcp', hostname: options.hostname ?? '0.0.0.0', port: options.port ?? 8000 }
    const accept = () => waiting.length ? Promise.resolve(waiting.shift()!) : new Promise<Connection>((resolve) => takers.push(resolve))
    return {
        addr, rid: 0, accept, close() {}, ref() {}, unref() {},
        async *[Symbol.asyncIterator]() {
            while (true) yield await accept()
        },
    }
}
function serveHttp(connection: { request?: Request }) {
    let given = false
    const nextRequest = () => {
        const next = given ? null : connection
        given = true
        return Promise.resolve(next)
    }
    return {
        rid: 0, nextRequest, close() {},
        async *[Symbol.asyncIterator]() {
            const next = await nextRequest()
            if (next) yield next
        },
    }
}

/** A WebSocket is made of the request as Deno made it ; the function does not end while it is open. */
function upgraded(request: Request, options?: Deno.UpgradeWebSocketOptions) {
    const made = upgradeWebSocket(raw.get(request) ?? request, options)
    working(new Promise<void>((closed) => made.socket.addEventListener('close', () => closed())))
    return made
}

Object.assign(Deno, { serve: servedByDeno, listen, serveHttp, upgradeWebSocket: upgraded })

/** A server of `node:http` (Express, Fastify) listens on a port of its own, whichever it asks for : it is asked there. */
const listenForNode = Server.prototype.listen
Server.prototype.listen = function (this: InstanceType<typeof Server>, ...given: unknown[]) {
    const listening = given.find((one) => typeof one === 'function') as (() => void) | undefined
    this.once('listening', () => {
        const { port } = this.address() as { port: number }
        serves((request) => {
            const { pathname, search, host } = new URL(request.url)
            const headers = new Headers(request.headers)
            headers.set('x-forwarded-host', host)
            const { method, body, signal } = request
            return fetch(`http://127.0.0.1:${port}${pathname}${search}`, { method, headers, body, signal, redirect: 'manual' })
        })
    })
    return listenForNode.call(this, 0, '127.0.0.1', listening)
} as typeof listenForNode

/** The module of the function is there : what it serves with, when it called none of the above. */
export function loaded(module: Record<string, unknown>) {
    isLoaded = true
    const given = module.default as { fetch?: Handler } | Handler | undefined
    const found = typeof given === 'function' ? given : given?.fetch?.bind(given)
    if (found && !handler) serves(found as Handler)
    if (!handler) {
        // A server of node:http says that it listens a moment later.
        setTimeout(() => {
            if (handler) return
            console.error(`${asked.name} serves nothing : it calls no Deno.serve and exports no default { fetch }`)
            exit(1)
        }, 2_000)
    }
}

// The engine : `stop` lets what is being done come to its end, the end of the input does not.
;(async () => {
    for await (const said of Deno.stdin.readable) {
        if (!new TextDecoder().decode(said).includes('stop')) continue
        setInterval(() => busy === 0 && end('termination'), 50)
    }
    end('termination')
})()
