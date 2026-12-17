// The client in Node.js : supabase-js, the engine of the project started next to the app when it does not run.
//
//   import { createClient } from '<this package>'          (its name : CLIENT_PACKAGE of src/names.js)
//   const supabase = createClient(process.env.SUPABASE_URL, process.env.SUPABASE_ANON_KEY)
//
// `apiMaker.engine` : 'auto' (the default : the engine of ./api_maker when the URL is a local one), 'local' (always
// the engine of the folder), 'remote' (the URL only), 'off' (plain supabase-js). API_MAKER=off in the environment is
// 'off' for every client : back to Supabase in one variable. API_MAKER_SHADOW=1 (or `apiMaker.shadow`) : the client
// stays on Supabase, and each read is tried on the engine too ; what differs shows on the page Shadow mode of the panel.
//
// The engine of the folder runs inside this process (src/library.js) : supabase-js's requests and Realtime's socket
// reach it through the library of the engine, never over HTTP. Only a remote URL is HTTP. `apiMaker.listen` opens the
// ports of the project too (its APIs for browsers, the admin panel) : one process of a machine may.
export * from '@supabase/supabase-js'
import { createClient as createSupabaseClient } from '@supabase/supabase-js'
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
 * supabase-js's createClient, the engine of the project attached first (started when it does not run).
 * @type {typeof import('./index.d.ts').createClient}
 */
export function createClient(url, key, options) {
    const { apiMaker, ...rest } = options ?? {}
    const mode = process.env.API_MAKER === 'off' ? 'off' : (apiMaker?.engine ?? 'auto')
    if (mode === 'off') return createSupabaseClient(url, key, rest)
    const shadow = process.env.API_MAKER_SHADOW === '1' || apiMaker?.shadow === true
    if (shadow) {
        // Supabase answers the app ; the engine of the folder, in this process, is tried beside it.
        const folder = projectFolder(apiMaker?.project)
        if (!folder) return createSupabaseClient(url, key, rest)
        let engine
        try {
            engine = engineOf(folder, { listen: apiMaker?.listen === true })
        } catch (error) {
            // Nothing of shadow mode ever fails the app : without its engine it is Supabase alone.
            console.warn(`API Maker shadow mode is off : ${error?.message ?? error}`)
            return createSupabaseClient(url, key, rest)
        }
        const appFetch = rest.global?.fetch ?? globalThis.fetch.bind(globalThis)
        const checked = shadowFetch(appFetch, engine.describe(), key, undefined, engine.fetch)
        return createSupabaseClient(url, key, { ...rest, global: { ...rest.global, fetch: checked } })
    }
    if (mode === 'remote') return createSupabaseClient(url, key, rest)
    const folder = projectFolder(apiMaker?.project)
    if (!folder || (mode === 'auto' && !isLocal(url))) return createSupabaseClient(url, key, rest)
    // The engine of the folder in this process : every request of the client and Realtime's socket go to it through
    // the library. The keys stay the caller's : the engine of the project takes the same ones (they come from its
    // settings). The URL is kept for what supabase-js builds of it (the names of its storage) : no request goes there.
    const engine = engineOf(folder, { listen: apiMaker?.listen === true })
    return createSupabaseClient(url, key, {
        ...rest,
        global: { ...rest.global, fetch: engine.fetch },
        realtime: { ...rest.realtime, transport: engine.WebSocket },
    })
}
