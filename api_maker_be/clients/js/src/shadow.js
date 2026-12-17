// Shadow mode (API_MAKER_SHADOW=1) : the app keeps running on Supabase, and the engine is tried beside it. Supabase
// answers the app as before ; each read (GET and HEAD of /rest/v1) goes to the engine too, after, without slowing the
// app. What differs (the status, the count, the rows) is told to the engine (POST /am/v1/shadow), which keeps it for
// the page Shadow mode of the panel. Nothing of shadow mode ever fails or changes what the app gets.

/** The role a key of the client stands for : `anon` or `service_role`, from its prefix or its claims. */
export function roleOfKey(key) {
    if (typeof key !== 'string') return null
    if (key.startsWith('sb_publishable_')) return 'anon'
    if (key.startsWith('sb_secret_')) return 'service_role'
    const parts = key.split('.')
    if (parts.length !== 3) return null
    try {
        const claims = JSON.parse(Buffer.from(parts[1].replace(/-/g, '+').replace(/_/g, '/'), 'base64').toString('utf8'))
        return claims.role === 'anon' || claims.role === 'service_role' ? claims.role : null
    } catch {
        return null
    }
}

/** The key of the engine for a key of Supabase : the same role. */
function engineKey(engine, key) {
    const role = roleOfKey(key)
    if (role === 'anon') return engine.keys?.publishable ?? engine.keys?.anon ?? key
    if (role === 'service_role') return engine.keys?.secret ?? engine.keys?.service_role ?? key
    return key
}

/** Whether a request is a read of the database the engine can answer the same way. */
export function isRead(method, path) {
    return (method === 'GET' || method === 'HEAD') && path.startsWith('/rest/v1/')
}

/**
 * The first place two answers of JSON differ : `$[0].title`, `$.length`, `$` ; `null` when they are the same.
 * Keys of objects are compared whatever their order.
 */
export function firstDifference(left, right, at = '$') {
    if (Object.is(left, right)) return null
    if (Array.isArray(left) && Array.isArray(right)) {
        if (left.length !== right.length) return `${at}.length`
        for (let index = 0; index < left.length; index++) {
            const found = firstDifference(left[index], right[index], `${at}[${index}]`)
            if (found) return found
        }
        return null
    }
    if (left && right && typeof left === 'object' && typeof right === 'object' && !Array.isArray(left) && !Array.isArray(right)) {
        const keys = [...new Set([...Object.keys(left), ...Object.keys(right)])].sort()
        for (const key of keys) {
            const found = firstDifference(left[key], right[key], `${at}.${key}`)
            if (found) return found
        }
        return null
    }
    return at
}

/** The headers of a request as a plain object, the keys swapped for the engine's. */
function headersFor(init, request, key, engine) {
    const headers = new Headers(request?.headers ?? init?.headers ?? {})
    const apikey = headers.get('apikey')
    if (apikey) headers.set('apikey', engineKey(engine, apikey))
    const authorization = headers.get('authorization')
    if (authorization && authorization === `Bearer ${apikey ?? key}`) headers.set('authorization', `Bearer ${engineKey(engine, apikey ?? key)}`)
    return headers
}

async function bodyOf(answer) {
    const text = await answer.text()
    try {
        return JSON.parse(text)
    } catch {
        return text
    }
}

/**
 * supabase-js's fetch for shadow mode : the request goes to Supabase as it is (its answer is the app's) ; a read goes to
 * the engine too, afterwards, and what differs is told to the engine.
 * @param {typeof fetch} primary the fetch of the app
 * @param {{ api: string, keys?: object } | Promise<{ api: string, keys?: object }>} engine the engine, as engine.json
 *   describes it
 * @param {string} key the key the client was made with
 * @param {(promise: Promise<void>) => void} [track] given every comparison (the tests wait for them)
 * @param {typeof fetch} [engineFetch] how the engine is reached : the engine of the folder in this process (no network)
 */
export function shadowFetch(primary, engine, key, track = () => {}, engineFetch = primary) {
    return async (input, init) => {
        const answer = await primary(input, init)
        try {
            const request = typeof Request !== 'undefined' && input instanceof Request ? input : null
            const url = new URL(request ? request.url : String(input))
            const method = (request?.method ?? init?.method ?? 'GET').toUpperCase()
            if (isRead(method, url.pathname)) {
                const theirs = answer.clone()
                track(compare(engineFetch, engine, method, url, init, request, key, theirs))
            }
        } catch {
            // Shadow mode never touches what the app gets.
        }
        return answer
    }
}

async function compare(primary, engine, method, url, init, request, key, theirs) {
    try {
        engine = await engine
        const headers = headersFor(init, request, key, engine)
        const ours = await primary(`${engine.api}${url.pathname}${url.search}`, { method, headers })
        const said = { supabase: theirs.status, engine: ours.status }
        let difference = null
        if (theirs.status !== ours.status) {
            difference = 'status'
        } else if ((theirs.headers.get('content-range') ?? '') !== (ours.headers.get('content-range') ?? '')) {
            difference = 'content-range'
        } else if (method !== 'HEAD') {
            difference = firstDifference(await bodyOf(theirs), await bodyOf(ours))
        }
        if (!difference) return
        await primary(`${engine.api}/am/v1/shadow`, {
            method: 'POST',
            headers: { 'content-type': 'application/json' },
            body: JSON.stringify({
                method,
                path: url.pathname,
                query: url.search.replace(/^\?/, ''),
                status: said,
                difference,
                role: roleOfKey(headers.get('apikey')) ?? 'user',
            }),
        })
    } catch {
        // An engine which does not answer is no difference the app should see.
    }
}
