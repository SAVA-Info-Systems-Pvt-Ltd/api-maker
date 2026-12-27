// @supabase/ssr with API Maker as the engine, for the server of Next.js, SvelteKit, Nuxt, Remix or Astro : the same functions,
// which keep the session in cookies.
//
//   import { createServerClient } from '<this package>/ssr'          (its name : CLIENT_PACKAGE of src/names.js)
//
// The engine is found as createClient finds it (src/index.js) : the one of ./api_maker, in this process, for a local URL ;
// the `apiMaker` block of the options, API_MAKER=off and API_MAKER=local are the same. A browser gets @supabase/ssr itself (ssr-browser.js).
export * from '@supabase/ssr'
import { createBrowserClient as createSupabaseBrowserClient, createServerClient as createSupabaseServerClient } from '@supabase/ssr'
import { attached } from './attach.js'

/**
 * createServerClient of @supabase/ssr, the engine of the project attached first.
 * @type {typeof import('./ssr.d.ts').createServerClient}
 */
export function createServerClient(url, key, options) {
    return attached(createSupabaseServerClient, url, key, options)
}

/**
 * createBrowserClient of @supabase/ssr, where a component of the browser is rendered on the server first.
 * @type {typeof import('./ssr.d.ts').createBrowserClient}
 */
export function createBrowserClient(url, key, options) {
    return attached(createSupabaseBrowserClient, url, key, options)
}
