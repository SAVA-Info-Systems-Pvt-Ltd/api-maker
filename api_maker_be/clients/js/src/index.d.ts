// The types of the client : supabase-js's, and createClient with the same generics (createClient<Database>(…) keeps
// its types) and the `apiMaker` options.
export * from '@supabase/supabase-js'
import type { SupabaseClient, SupabaseClientOptions } from '@supabase/supabase-js'

/** Where the engine comes from. */
export interface ApiMakerOptions {
    /** 'auto' (default, or what API_MAKER=local or remote says) : the engine of ./api_maker for a local URL ; 'local' : always ; 'remote' : the URL only ; 'off' : plain supabase-js. */
    engine?: 'auto' | 'local' | 'remote' | 'off'
    /** The api_maker folder (default ./api_maker). */
    project?: string
    /** Shadow mode (or API_MAKER_SHADOW=1) : Supabase answers the app, each read is tried on the engine too. */
    shadow?: boolean
    /** The engine of the folder runs inside this process ; `listen` opens the ports of the project too (its APIs for browsers, the admin panel). One process of a machine may. */
    listen?: boolean
}

type Schemas<Database> = Omit<Database, '__InternalSupabase'>

export declare const createClient: <
    Database = any,
    SchemaNameOrClientOptions extends (string & keyof Schemas<Database>) | { PostgrestVersion: string } = 'public' extends keyof Schemas<Database>
        ? 'public'
        : string & keyof Schemas<Database>,
    SchemaName extends string & keyof Schemas<Database> = SchemaNameOrClientOptions extends string & keyof Schemas<Database>
        ? SchemaNameOrClientOptions
        : 'public' extends keyof Schemas<Database>
          ? 'public'
          : string & keyof Schemas<Database>,
>(
    supabaseUrl: string,
    supabaseKey: string,
    options?: SupabaseClientOptions<SchemaName> & { apiMaker?: ApiMakerOptions },
) => SupabaseClient<Database, SchemaNameOrClientOptions, SchemaName>
