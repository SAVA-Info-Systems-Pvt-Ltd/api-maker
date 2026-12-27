// The client in Node.js : supabase-js, the engine of the project started next to the app when it does not run.
//
//   import { createClient } from '<this package>'          (its name : CLIENT_PACKAGE of src/names.js)
//   const supabase = createClient(process.env.SUPABASE_URL, process.env.SUPABASE_ANON_KEY)
//
// `apiMaker.engine` : 'auto' (the default : the engine of ./api_maker when the URL is a local one), 'local' (always
// the engine of the folder), 'remote' (the URL only), 'off' (plain supabase-js). API_MAKER=off in the environment is
// 'off' for every client : back to Supabase in one variable. API_MAKER=local is 'local' where the code says nothing : for an app
// whose server and whose browsers share one public URL. API_MAKER_SHADOW=1 (or `apiMaker.shadow`) : the client
// stays on Supabase, and each read is tried on the engine too ; what differs shows on the page Shadow mode of the panel.
//
// The engine of the folder runs inside this process (src/library.js) : supabase-js's requests and Realtime's socket
// reach it through the library of the engine, never over HTTP. Only a remote URL is HTTP. `apiMaker.listen` opens the
// ports of the project too (its APIs for browsers, the admin panel) : one process of a machine may.
export * from '@supabase/supabase-js'
import { createClient as createSupabaseClient } from '@supabase/supabase-js'
import { attached } from './attach.js'

/**
 * supabase-js's createClient, the engine of the project attached first (started when it does not run).
 * @type {typeof import('./index.d.ts').createClient}
 */
export function createClient(url, key, options) {
    return attached(createSupabaseClient, url, key, options)
}
