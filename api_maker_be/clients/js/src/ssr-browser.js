// `/ssr` in a browser, a worker or an edge runtime : @supabase/ssr itself, against the URL it is given (an API Maker server, or
// Supabase). No Node.js code : nothing is started here.
export * from '@supabase/ssr'
import { createBrowserClient as createSupabaseBrowserClient, createServerClient as createSupabaseServerClient } from '@supabase/ssr'

/** The options without the `apiMaker` block, which the Node.js build alone reads. */
const own = options => {
    if (!options) return options
    const { apiMaker: _ignored, ...rest } = options
    return rest
}

/** @type {typeof import('./ssr.d.ts').createBrowserClient} */
export function createBrowserClient(url, key, options) {
    return createSupabaseBrowserClient(url, key, own(options))
}

/** @type {typeof import('./ssr.d.ts').createServerClient} */
export function createServerClient(url, key, options) {
    return createSupabaseServerClient(url, key, own(options))
}
