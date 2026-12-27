// `g` in the app : `g.sys` of the code of API Maker (custom APIs, hooks, schedulers), called from the app's own
// process. The same calls, with the same arguments and the same answers : code moves between a custom API and the app
// as it is.
//
//   import { createG } from '<this package>/g'                (its name : CLIENT_PACKAGE of src/names.js)
//   const g = createG()
//   const notes = await g.sys.db.gen.getAllGen({ instance: 'supabase', database: 'postgres', collection: 'public.notes' })
//
// Each call is made by the engine for the project's account, as its code makes it : it needs the project's secret key,
// so `g` belongs to code which runs on a server, never in a browser. The engine is found at the first call :
// - `url` and `key` of the options (or SUPABASE_URL, and SUPABASE_SECRET_KEY or SUPABASE_SERVICE_ROLE_KEY) name an
//   engine elsewhere : any runtime with `fetch` (Node.js, Bun, Deno, a worker).
// - In Node.js, Bun and Deno (g-node.js), with a local URL or none, the engine of ./api_maker runs inside this process :
//   each call is a call of the library of the engine (src/library.js), no HTTP and no key.
// The wire of an engine elsewhere : `POST <engine>/am/v1/sys/<call>`, the arguments as a list of JSON
// (clients/spec/README.md).
import { CACHE_METHODS, DB_METHODS, STREAM_METHODS, SYSTEM_METHODS } from './calls.js'
import { ObjectId, dec, enc } from './values.js'

export { ObjectId }

/** Where the calls are made, on the engine. */
const PATH = '/am/v1/sys/'

/** The environment of the process : Node.js and Bun have `process.env`, Deno its own, a worker none. */
function environment() {
    if (typeof process !== 'undefined' && process.env) return process.env
    try {
        if (typeof Deno !== 'undefined') return Deno.env.toObject()
    } catch {
        // Deno without --allow-env : nothing of the environment.
    }
    return {}
}

/** Whether a URL is one of this machine. */
function isLocal(url) {
    try {
        const { hostname } = new URL(url)
        return hostname === '127.0.0.1' || hostname === 'localhost' || hostname === '[::1]' || hostname === '::1'
    } catch {
        return false
    }
}

/**
 * What a call throws, as the code of API Maker gets it : the list of its errors, which says its reason the way any error
 * does (`error.message`, `${error}`). Neither is a key of the list.
 */
function thrown(errors) {
    if (!Array.isArray(errors)) return errors
    const reasonOf = (error) => (typeof error?.message === 'string' ? error.message : typeof error === 'object' ? JSON.stringify(error) : String(error))
    const message = errors.map(reasonOf).join(' ; ')
    const hidden = (value) => ({ value, enumerable: false, configurable: true, writable: true })
    return Object.defineProperties(errors, { message: hidden(message), toString: hidden(() => message) })
}

function errorsOf(code, message) {
    return thrown([{ code, message }])
}

/**
 * Where g's calls go : the engine, and the secret key it takes. The same decisions as createClient's (`engine`
 * `auto`, `local`, `remote` ; API_MAKER=local or remote where the code says none), and `API_MAKER=off` : the app runs on Supabase, which has no g. `local` attaches the
 * engine of the api_maker folder (the build of Node.js, g-node.js) : `null` when there is no folder, or no such build.
 */
async function engineOf(options, local) {
    const env = { ...environment(), ...options.env }
    if (env.API_MAKER === 'off' || options.engine === 'off') {
        throw errorsOf(503, 'API_MAKER=off : the app runs on Supabase, which has no g. g calls the API Maker engine.')
    }
    const mode = options.engine ?? (env.API_MAKER === 'local' || env.API_MAKER === 'remote' ? env.API_MAKER : 'auto')
    const url = options.url ?? env.SUPABASE_URL
    const key = options.key ?? env.SUPABASE_SECRET_KEY ?? env.SUPABASE_SERVICE_ROLE_KEY
    if (mode === 'local' || (mode === 'auto' && (!url || isLocal(url)))) {
        const engine = local ? await local(options, env) : null
        if (engine) return engine
        if (mode === 'local') {
            throw errorsOf(500, `No api_maker folder with a config.toml in ${options.cwd ?? (typeof process !== 'undefined' ? process.cwd() : '.')} : \`npx api-maker init\` makes one.`)
        }
    }
    if (!url) {
        throw errorsOf(500, 'No engine for g : run it next to an api_maker folder, or give `url` and `key` (or SUPABASE_URL and SUPABASE_SECRET_KEY).')
    }
    if (!key) {
        throw errorsOf(401, `No secret key for g : give \`key\` (or SUPABASE_SECRET_KEY, SUPABASE_SERVICE_ROLE_KEY). g makes the calls of the project's code, the secret key opens them.`)
    }
    return { api: url, key, attached: false }
}

/** What the engine answered a call : `{ ok, value }` or `{ ok, errors }`. Anything else says why it is no answer. */
async function answerOf(response, engine) {
    const text = await response.text()
    try {
        const said = JSON.parse(text)
        if (said && typeof said.ok === 'boolean') return said
    } catch {
        // No JSON : said below.
    }
    const message =
        response.status === 404
            ? `The engine at ${engine.api} does not answer the calls of g (HTTP 404) : it needs API Maker 4.7 or newer, in project mode.`
            : `The engine at ${engine.api} answered HTTP ${response.status} : ${text.slice(0, 200)}`
    return { ok: false, errors: errorsOf(response.status >= 400 ? response.status : 502, message) }
}

/** The calls of one `g` : the engine found once, at the first call. */
class Wire {
    constructor(options, local) {
        this.options = options
        this.local = local
        this.fetch = options.fetch ?? globalThis.fetch.bind(globalThis)
        this.found = null
    }

    engine() {
        if (!this.found) {
            this.found = engineOf(this.options, this.local)
            this.found.catch(() => {
                this.found = null
            })
        }
        return this.found
    }

    /** Sends a call to an engine reached by its URL. */
    async send(name, args, signal) {
        const engine = await this.engine()
        const request = {
            method: 'POST',
            headers: { ...this.options.headers, apikey: engine.key, 'content-type': 'application/json', 'x-am-values': 'tagged' },
            body: JSON.stringify(enc(args)),
            signal,
        }
        try {
            return { engine, response: await this.fetch(`${engine.api.replace(/\/+$/, '')}${PATH}${name}`, request) }
        } catch (error) {
            throw errorsOf(503, `The engine at ${engine.api} did not answer : ${error?.message ?? error}`)
        }
    }

    /** A call : its value, or its errors thrown. */
    async call(name, args) {
        const found = await this.engine()
        if (found.inProcess) {
            const said = saidHere(await found.inProcess.sys(name, JSON.stringify(enc(args)), true))
            if (said.ok) return dec(said.value)
            throw thrown(dec(said.errors))
        }
        const { engine, response } = await this.send(name, args)
        const said = await answerOf(response, engine)
        if (said.ok) return dec(said.value)
        throw thrown(dec(said.errors))
    }

    /** A call which hands its rows over as they arrive : each goes to `each`, which is awaited before the next. */
    async stream(name, query, each) {
        if (typeof each !== 'function') throw errorsOf(400, `g.sys.${name} takes a query and a function which gets each row.`)
        const found = await this.engine()
        if (found.inProcess) return streamHere(found.inProcess, name, query, each)
        const stop = new AbortController()
        const { engine, response } = await this.send(name, [query], stop.signal)
        if (!(response.headers.get('content-type') ?? '').includes('ndjson') || !response.body) {
            const said = await answerOf(response, engine)
            if (said.ok) return
            throw thrown(dec(said.errors))
        }
        const reader = response.body.getReader()
        const decoder = new TextDecoder()
        let kept = ''
        let done = null
        try {
            while (!done) {
                const read = await reader.read()
                kept += decoder.decode(read.value ?? new Uint8Array(), { stream: !read.done })
                let end
                while (!done && (end = kept.indexOf('\n')) >= 0) {
                    const line = kept.slice(0, end)
                    kept = kept.slice(end + 1)
                    if (!line.trim()) continue
                    const said = JSON.parse(line)
                    if (said.done) {
                        done = said.done
                        break
                    }
                    for (const row of dec(said.rows ?? [])) await each(row)
                }
                if (read.done && !done) throw errorsOf(502, `The engine at ${engine.api} stopped before the end of the rows of ${name}.`)
            }
        } catch (thrown) {
            // What the function threw ends the call : the engine stops reading the rows.
            stop.abort()
            throw thrown
        }
        // The last line came : the answer is over.
        await reader.cancel().catch(() => {})
        if (!done.ok) throw thrown(dec(done.errors))
    }
}

/** What the engine of this process answered a call : `{ ok, value }` or `{ ok, errors }`. */
function saidHere(answer) {
    try {
        const said = JSON.parse(answer.body.toString('utf8'))
        if (said && typeof said.ok === 'boolean') return said
    } catch {
        // No JSON : said below.
    }
    return { ok: false, errors: errorsOf(answer.status >= 400 ? answer.status : 502, `The engine answered ${answer.status} : ${answer.body.toString('utf8').slice(0, 200)}`) }
}

/** A call which hands its rows over, made by the engine of this process : its lines taken one at a time. */
async function streamHere(engine, name, query, each) {
    const answer = await engine.sys(name, JSON.stringify(enc([query])), true)
    if (answer.stream === null) {
        const said = saidHere(answer)
        if (said.ok) return
        throw thrown(dec(said.errors))
    }
    let done = null
    try {
        while (!done) {
            const { kind, data } = await engine.next(answer.stream)
            if (kind !== 1) throw errorsOf(502, `The engine stopped before the end of the rows of ${name}${kind === 3 ? ` : ${data.toString('utf8')}` : ''}.`)
            const said = JSON.parse(data.toString('utf8'))
            if (said.done) {
                done = said.done
                break
            }
            for (const row of dec(said.rows ?? [])) await each(row)
        }
    } catch (thrown) {
        // What the function threw ends the call : the engine stops reading the rows.
        engine.drop(answer.stream)
        throw thrown
    }
    // The last line came : the stream is over.
    engine.drop(answer.stream)
    if (!done.ok) throw thrown(dec(done.errors))
}

/** A call of `g.sys` the way the runner of JavaScript makes it. */
function methodOf(wire, name) {
    return (...args) => {
        // A lock is given back by its token, as every language sends it.
        if (name === 'system.releaseLock' && args[0] && typeof args[0] === 'object') args[0] = args[0].token
        return wire.call(name, args)
    }
}

/**
 * `g` for the app : `g.sys.db` (and `g.sys.db.gen`), `g.sys.system`, `g.sys.cache`, as the code of API Maker has them,
 * and `g.logger` (the console). This build reaches an engine by its URL : the build of Node.js (g-node.js) also
 * attaches the engine of the api_maker folder.
 * @type {typeof import('./g.d.ts').createG}
 */
export function createG(options = {}) {
    return createGWith(options, null)
}

/** [createG], with what attaches the engine of the api_maker folder : for the build of Node.js. */
export function createGWith(options, local) {
    const wire = new Wire(options ?? {}, local)
    const db = { gen: {} }
    for (const name of DB_METHODS) {
        db[name] = methodOf(wire, `db.${name}`)
        db.gen[`${name}Gen`] = methodOf(wire, `db.gen.${name}Gen`)
    }
    for (const name of STREAM_METHODS) {
        db[name] = (query, each) => wire.stream(`db.${name}`, query, each)
        db.gen[`${name}Gen`] = (query, each) => wire.stream(`db.gen.${name}Gen`, query, each)
    }
    const system = {}
    for (const name of SYSTEM_METHODS) system[name] = methodOf(wire, `system.${name}`)
    const cache = {}
    for (const name of CACHE_METHODS) cache[name] = methodOf(wire, `cache.${name}`)
    const log = (...parts) => console.log(...parts)
    const logger = { log, debug: (...parts) => console.debug(...parts), info: (...parts) => console.info(...parts), warn: (...parts) => console.warn(...parts), error: (...parts) => console.error(...parts) }
    return Object.freeze({
        sys: Object.freeze({ db: Object.freeze({ ...db, gen: Object.freeze(db.gen) }), system: Object.freeze(system), cache: Object.freeze(cache) }),
        logger: Object.freeze(logger),
        engine: () => wire.engine().then(({ api, attached, inProcess }) => ({ api, attached, inProcess: Boolean(inProcess) })),
    })
}
