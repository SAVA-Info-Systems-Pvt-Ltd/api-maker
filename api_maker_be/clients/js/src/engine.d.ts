/** The api_maker folder of the app, or null. */
export declare function projectFolder(named?: string, cwd?: string): string | null
/** What a running engine says of itself (.run/engine.json). */
export interface Engine {
    pid: number
    version: string
    project: string
    folder: string
    socket: string | null
    api: string
    panel: string
    mail: string
    keys: { anon: string; service_role: string; publishable: string | null; secret: string | null }
    token: string
}
/** The running engine of a folder, else one started. */
export declare function attach(folder: string, env?: NodeJS.ProcessEnv): Engine
