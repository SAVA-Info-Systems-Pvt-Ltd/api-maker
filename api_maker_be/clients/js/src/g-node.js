// `g` in Node.js : g.js, and the engine of the app's api_maker folder inside this process when no engine elsewhere is
// named : each call is a call of the library of the engine (src/library.js), never HTTP. Bun and Deno take this build too.
import { projectFolder } from './engine.js'
import { ObjectId, createGWith } from './g.js'
import { engineOf } from './library.js'

export { ObjectId }

/** The engine of the api_maker folder in this process, when the folder is there. */
async function attached(options, env) {
    const folder = projectFolder(options.project, options.cwd)
    if (!folder) return null
    try {
        const engine = engineOf(folder, { listen: options.listen === true, env: { ...process.env, ...options.env } })
        return { api: null, attached: true, inProcess: engine }
    } catch (error) {
        // What keeps the engine from running here is said as every error of g : a list.
        throw [{ code: 503, message: error?.message ?? String(error) }]
    }
}

/**
 * `g` for the app : the calls of `g.sys` of the code of API Maker, made by the engine of ./api_maker (or the one named).
 * @type {typeof import('./g.d.ts').createG}
 */
export function createG(options = {}) {
    return createGWith(options, attached)
}
