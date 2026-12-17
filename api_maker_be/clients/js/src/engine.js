// The engine program of a project, from Node.js : found (AM_ENGINE_PATH, else the package of this machine), its verbs run
// (`supabase migration up`…), attached (the running one of the folder, else one started, described by its
// .run/engine.json) for an app which wants the engine as a process of its own. The clients do not attach it : they run
// the engine of the folder inside the app's process (src/library.js).
import { execFileSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { createRequire } from 'node:module'
import path from 'node:path'
import { ENGINE_PACKAGE } from './names.js'

const require = createRequire(import.meta.url)

/** The api_maker folder of the app : the one named, else ./api_maker of the current folder. `null` when there is none. */
export function projectFolder(named, cwd = process.cwd()) {
    const folder = path.resolve(cwd, named ?? process.env.API_MAKER_PROJECT ?? 'api_maker')
    return existsSync(path.join(folder, 'config.toml')) ? folder : null
}

/**
 * How the engine's commands are run : the program named by AM_ENGINE_PATH, else the launcher of the engine package
 * (ENGINE_PACKAGE, src/names.js), which finds the program of this machine.
 * @returns {{ command: string, prefix: string[] }}
 */
export function engineCommand(env = process.env) {
    if (env.AM_ENGINE_PATH) return { command: env.AM_ENGINE_PATH, prefix: [] }
    let launcher
    try {
        launcher = require.resolve(`${ENGINE_PACKAGE}/bin/api-maker.js`)
    } catch {
        throw new Error(
            `The API Maker engine is not installed for this machine : npm install ${ENGINE_PACKAGE} ` +
                '(or set AM_ENGINE_PATH to an api_maker_be program).',
        )
    }
    return { command: process.execPath, prefix: [launcher] }
}

/** The arguments of a project verb : the program takes `project <verb>`, the launcher maps the verb itself. */
export function verbArguments(verb, args, env = process.env) {
    return env.AM_ENGINE_PATH ? ['project', verb, ...args] : [verb, ...args]
}

/**
 * The running engine of a folder, else one started : what its .run/engine.json says (`api`, `panel`, `keys`, `pid`).
 * Synchronous : the first createClient of a process waits for the engine, the next ones find it.
 */
export function attach(folder, env = process.env) {
    const { command, prefix } = engineCommand(env)
    const out = execFileSync(command, [...prefix, ...verbArguments('attach', ['--json', `--dir=${folder}`], env)], {
        encoding: 'utf8',
        env,
        stdio: ['ignore', 'pipe', 'pipe'],
        maxBuffer: 1024 * 1024,
    })
    return described(out)
}

/** What the engine printed of itself : the JSON object from the first `{` (lines may come before it). */
function described(out) {
    const start = out.indexOf('{')
    if (start < 0) throw new Error(`The engine did not describe itself : ${out}`)
    return JSON.parse(out.slice(start))
}
