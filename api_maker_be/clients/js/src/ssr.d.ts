// The types of `/ssr` : the ones of @supabase/ssr, and its two functions with the `apiMaker` options.
export * from '@supabase/ssr'
import type {
    CookieMethodsBrowser,
    CookieMethodsBrowserDeprecated,
    CookieMethodsServer,
    CookieMethodsServerDeprecated,
    CookieOptionsWithName,
} from '@supabase/ssr'
import type { SupabaseClient, SupabaseClientOptions } from '@supabase/supabase-js'
import type { ApiMakerOptions } from './index.d.ts'

type Schemas<Database> = Omit<Database, '__InternalSupabase'>
type FirstSchema<Database> = 'public' extends keyof Schemas<Database> ? 'public' : string & keyof Schemas<Database>

interface Shared {
    cookieOptions?: CookieOptionsWithName
    cookieEncoding?: 'raw' | 'base64url'
    apiMaker?: ApiMakerOptions
}
type OfServer<Cookies> = Shared & { cookies: Cookies }
type OfBrowser = Shared & { isSingleton?: boolean }

export declare function createServerClient<Database = any, SchemaName extends string & keyof Schemas<Database> = FirstSchema<Database>>(
    supabaseUrl: string,
    supabaseKey: string,
    options: SupabaseClientOptions<SchemaName> & OfServer<CookieMethodsServerDeprecated>,
): SupabaseClient<Database, SchemaName>
export declare function createServerClient<Database = any, SchemaName extends string & keyof Schemas<Database> = FirstSchema<Database>>(
    supabaseUrl: string,
    supabaseKey: string,
    options: SupabaseClientOptions<SchemaName> & OfServer<CookieMethodsServer>,
): SupabaseClient<Database, SchemaName>

export declare function createBrowserClient<Database = any, SchemaName extends string & keyof Schemas<Database> = FirstSchema<Database>>(
    supabaseUrl: string,
    supabaseKey: string,
    options?: SupabaseClientOptions<SchemaName> & OfBrowser & { cookies?: CookieMethodsBrowser },
): SupabaseClient<Database, SchemaName>
export declare function createBrowserClient<Database = any, SchemaName extends string & keyof Schemas<Database> = FirstSchema<Database>>(
    supabaseUrl: string,
    supabaseKey: string,
    options?: SupabaseClientOptions<SchemaName> & OfBrowser & { cookies: CookieMethodsBrowserDeprecated },
): SupabaseClient<Database, SchemaName>
