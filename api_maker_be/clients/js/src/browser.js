// The client in a browser, a worker or an edge runtime : supabase-js itself, against the URL it is given (an API Maker
// server, or Supabase). No Node.js code : nothing is started here.
export * from '@supabase/supabase-js'
import { createClient as createSupabaseClient } from '@supabase/supabase-js'

/**
 * supabase-js's createClient : the `apiMaker` block of the options is read by the Node.js build only.
 * @type {typeof import('./index.d.ts').createClient}
 */
export function createClient(url, key, options) {
    const { apiMaker: _ignored, ...rest } = options ?? {}
    return createSupabaseClient(url, key, rest)
}
