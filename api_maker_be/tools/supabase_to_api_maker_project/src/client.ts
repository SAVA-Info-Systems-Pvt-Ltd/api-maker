// The one line a move to API Maker changes :
//     import { createClient } from '@sava-info-systems/api-maker-client'
// Everything else in this project stays as it is.
import { createClient } from '@supabase/supabase-js'
import type { Database } from './database.types'

/** A client of TeamBoard : the URL and key of the project, and the token of a user when the caller has one. */
export function makeClient(url: string, key: string, accessToken?: string) {
    return createClient<Database>(url, key, {
        auth: { persistSession: false, autoRefreshToken: false, detectSessionInUrl: false },
        global: accessToken ? { headers: { Authorization: `Bearer ${accessToken}` } } : undefined,
    })
}

export type TeamBoardClient = ReturnType<typeof makeClient>
