// The client in Node.js : supabase-js, the engine of the project started next to the app when it does not run.
//
//   import { createClient } from '<this package>'          (its name : CLIENT_PACKAGE of src/names.js)
//   const supabase = createClient(process.env.SUPABASE_URL, process.env.SUPABASE_ANON_KEY)
//
// `apiMaker.engine` : 'auto' (the default : the engine of ./api_maker when the URL is a local one), 'local' (always
// the engine of the folder), 'remote' (the URL only), 'off' (plain supabase-js). API_MAKER=off in the environment is
// 'off' for every client : back to Supabase in one variable. API_MAKER_SHADOW=1 (or `apiMaker.shadow`) : the client
// stays on Supabase, and each read is tried on the engine too ; what differs shows on the page Shadow mode of the panel.
export * from '@supabase/supabase-js'
import { createClient as createSupabaseClient } from '@supabase/supabase-js'
import { attach, projectFolder } from './engine.js'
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
        // Supabase answers the app ; the engine of the folder is tried beside it.
        const folder = projectFolder(apiMaker?.project)
        if (!folder) return createSupabaseClient(url, key, rest)
        const engine = attach(folder)
        const appFetch = rest.global?.fetch ?? globalThis.fetch.bind(globalThis)
        return createSupabaseClient(url, key, { ...rest, global: { ...rest.global, fetch: shadowFetch(appFetch, engine, key) } })
    }
    if (mode === 'remote') return createSupabaseClient(url, key, rest)
    const folder = projectFolder(apiMaker?.project)
    if (!folder || (mode === 'auto' && !isLocal(url))) return createSupabaseClient(url, key, rest)
    const engine = attach(folder)
    // The keys stay the caller's : the engine of the project takes the same ones (they come from its settings).
    return createSupabaseClient(engine.api ?? url, key, rest)
}
