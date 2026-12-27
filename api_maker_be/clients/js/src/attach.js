// A client of supabase-js with the engine of the app's folder attached : what createClient (index.js) and createServerClient
// (ssr.js) share. `create` makes the client, with supabase-js's own arguments : supabase-js's createClient, or a function of
// @supabase/ssr which calls it.
import { projectFolder } from './engine.js'
import { engineOf } from './library.js'
import { shadowFetch } from './shadow.js'

/** Whether a URL is one of this machine (where an engine next to the app answers). */
function isLocal(url) {
    try {
        const { hostname } = new URL(url)
        return hostname === '127.0.0.1' || hostname === 'localhost' || hostname === '[::1]' || hostname === '::1'
    } catch {
        return false
    }
}

/**
 * How a client finds its engine : API_MAKER=off is over everything, then what the code says (`engine`), then API_MAKER=local or
 * remote, else `auto`. (An app which renders on its server has one public URL for the server and the browser : API_MAKER=local
 * keeps the requests of the server in its process, without a word in the code.)
 */
export function modeOf(said, named) {
    if (named === 'off') return 'off'
    return said ?? (named === 'local' || named === 'remote' ? named : 'auto')
}

/** `create(url, key, options)`, the engine of the project attached first (started when it does not run). */
export function attached(create, url, key, options) {
    const { apiMaker, ...rest } = options ?? {}
    const mode = modeOf(apiMaker?.engine, process.env.API_MAKER)
    if (mode === 'off') return create(url, key, rest)
    const shadow = process.env.API_MAKER_SHADOW === '1' || apiMaker?.shadow === true
    if (shadow) {
        // Supabase answers the app ; the engine of the folder, in this process, is tried beside it.
        const folder = projectFolder(apiMaker?.project)
        if (!folder) return create(url, key, rest)
        let engine
        try {
            engine = engineOf(folder, { listen: apiMaker?.listen === true })
        } catch (error) {
            // Nothing of shadow mode ever fails the app : without its engine it is Supabase alone.
            console.warn(`API Maker shadow mode is off : ${error?.message ?? error}`)
            return create(url, key, rest)
        }
        const appFetch = rest.global?.fetch ?? globalThis.fetch.bind(globalThis)
        const checked = shadowFetch(appFetch, engine.describe(), key, undefined, engine.fetch)
        return create(url, key, { ...rest, global: { ...rest.global, fetch: checked } })
    }
    if (mode === 'remote') return create(url, key, rest)
    const folder = projectFolder(apiMaker?.project)
    if (!folder || (mode === 'auto' && !isLocal(url))) return create(url, key, rest)
    // The engine of the folder in this process : every request of the client and Realtime's socket go to it through
    // the library. The keys stay the caller's : the engine of the project takes the same ones (they come from its
    // settings). The URL is kept for what supabase-js builds of it (the names of its storage) : no request goes there.
    const engine = engineOf(folder, { listen: apiMaker?.listen === true })
    return create(url, key, {
        ...rest,
        global: { ...rest.global, fetch: engine.fetch },
        realtime: { ...rest.realtime, transport: engine.WebSocket },
    })
}
