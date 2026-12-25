// The types of `g` for the app : `g.sys` is the one the code of API Maker has (`IAMGlobalSys` of the declarations of
// API Maker, ./types.d.ts), its calls typed the same way. The rows of your tables :
//
//     import type { Database } from './api_maker/types/database.types'
//     import type { SupabaseTables } from '<this package>/g'
//     declare module '<this package>/types' {
//         interface IAMDatabaseTables extends SupabaseTables<Database> {}
//     }
import type { IAMGlobalLogger, IAMGlobalSys } from './types.js'

/** Where `g` finds its engine : the engine of the api_maker folder inside this process (Node.js, Bun, Deno), else `url` and `key`. */
export interface GOptions {
    /** The engine's URL (default SUPABASE_URL). A URL of another machine is reached over HTTP ; a local one, or none, runs the engine of the folder inside this process in Node.js, Bun and Deno (no HTTP, no key). */
    url?: string
    /** The project's secret key for an engine reached by its URL : `sb_secret_…` or the `service_role` key (default SUPABASE_SECRET_KEY, else SUPABASE_SERVICE_ROLE_KEY). The engine in this process takes none. */
    key?: string
    /** 'auto' (default) : the folder's engine for a local URL or none ; 'local' : always the folder's ; 'remote' : `url` only ; 'off' : no g. */
    engine?: 'auto' | 'local' | 'remote' | 'off'
    /** The api_maker folder (default ./api_maker, or API_MAKER_PROJECT). */
    project?: string
    /** The folder `project` is read from (default the current folder). */
    cwd?: string
    /** Headers sent with every call (a proxy's own). */
    headers?: Record<string, string>
    /** The fetch the calls go through (default globalThis.fetch). */
    fetch?: typeof fetch
    /** Variables read before the environment's (SUPABASE_URL, SUPABASE_SECRET_KEY, API_MAKER, AM_ENGINE_LIBRARY…). */
    env?: Record<string, string | undefined>
    /** The engine in this process opens the ports of the project too (its APIs for browsers, the admin panel) : one process of a machine may. */
    listen?: boolean
}

/** `g` of the app : what the code of API Maker gets, but the request and the answer, which the app has its own of. */
export interface G {
    /** The calls of the code of API Maker : `g.sys.db` (and `g.sys.db.gen`), `g.sys.system`, `g.sys.cache`. Each throws the list of its errors. */
    readonly sys: Omit<IAMGlobalSys, 'test'>
    /** The console, under the names of the logger of the code of API Maker. */
    readonly logger: IAMGlobalLogger
    /** The engine the calls go to, found at the first call : `inProcess` when it is the engine of the folder inside this process (`api` is null then). */
    engine(): Promise<{ api: string | null; attached: boolean; inProcess: boolean }>
}

/** `g` for the app : nothing is reached until the first call. */
export declare function createG(options?: GOptions): G

/** The id of a row of MongoDB : what the engine answers as one, and what can be sent as one. */
export declare class ObjectId {
    constructor(hex: string)
    readonly hex: string
    readonly _bsontype: 'ObjectId'
    toHexString(): string
    toString(): string
    toJSON(): string
    equals(other: unknown): boolean
}

type SupabaseSchemas<Database> = Omit<Database, '__InternalSupabase'>

/**
 * The tables and views of a `Database` of `supabase gen types typescript`, as `IAMDatabaseTables` wants them : the
 * instance (default `supabase`), the database (default `postgres`), then `<schema>.<table>` → its row.
 */
export type SupabaseTables<Database, Instance extends string = 'supabase', DatabaseName extends string = 'postgres'> = {
    [I in Instance]: {
        [D in DatabaseName]: {
            [Key in {
                [S in keyof SupabaseSchemas<Database> & string]:
                    | `${S}.${keyof (SupabaseSchemas<Database>[S] extends { Tables: infer T } ? T : {}) & string}`
                    | `${S}.${keyof (SupabaseSchemas<Database>[S] extends { Views: infer V } ? V : {}) & string}`
            }[keyof SupabaseSchemas<Database> & string]]: Key extends `${infer S}.${infer N}`
                ? S extends keyof SupabaseSchemas<Database>
                    ? SupabaseSchemas<Database>[S] extends { Tables: infer T }
                        ? N extends keyof T
                            ? T[N] extends { Row: infer R }
                                ? R
                                : never
                            : SupabaseSchemas<Database>[S] extends { Views: infer V }
                              ? N extends keyof V
                                  ? V[N] extends { Row: infer R }
                                      ? R
                                      : never
                                  : never
                              : never
                        : never
                    : never
                : never
        }
    }
}
