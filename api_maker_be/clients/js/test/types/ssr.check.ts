// What the types of `/ssr` give an app : the ones of @supabase/ssr, the tables of its Database, and the `apiMaker` options.
// Checked by test/ssr.test.js with the compiler of TypeScript (AM_TEST_TYPESCRIPT names its package).
import { createBrowserClient, createServerClient, parseCookieHeader, type CookieOptions } from '@sava-info-systems/api-maker-client/ssr'
import type { SupabaseClient } from '@supabase/supabase-js'
import type { Database } from './database.types.js'

declare const store: { getAll(): { name: string; value: string }[]; set(name: string, value: string, options: CookieOptions): void }

/** As the server of a Next.js app writes it. */
export function onServer(request?: Request) {
    return createServerClient<Database>('http://127.0.0.1:54321', 'key', {
        cookies: {
            getAll: () => (request ? parseCookieHeader(request.headers.get('cookie') ?? '').map(({ name, value }) => ({ name, value: value ?? '' })) : store.getAll()),
            setAll: all => all.forEach(({ name, value, options }) => store.set(name, value, options)),
        },
        apiMaker: { engine: 'local', project: './api_maker' },
    })
}

export async function rows() {
    const client: SupabaseClient<Database> = onServer()
    const { data } = await client.from('notes').select('id, text').limit(1).single()
    const text: string | undefined = data?.text
    // @ts-expect-error : public.notes has no such column
    data?.title
    const inBrowser = createBrowserClient<Database>('https://api.example.com', 'key')
    const { data: all } = await inBrowser.from('notes').select()
    const first: number | undefined = all?.[0]?.id
    // @ts-expect-error : no such engine
    createBrowserClient('https://api.example.com', 'key', { apiMaker: { engine: 'nowhere' } })
    // @ts-expect-error : a server says where its cookies are
    createServerClient('https://api.example.com', 'key', {})
    return [text, first]
}
