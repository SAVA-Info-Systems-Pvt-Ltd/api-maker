// What the suite records of each answer : the parts a client relies on, the same for every target.

interface PostgrestLike {
    data: unknown
    error: { code?: string; message?: string; details?: string | null; hint?: string | null } | null
    count?: number | null
    status: number
}

/** A database answer (REST, RPC) : status, count, rows, PostgREST's error. */
export function rest(res: PostgrestLike) {
    return {
        status: res.status,
        count: res.count ?? null,
        data: res.data ?? null,
        error: res.error
            ? {
                  code: res.error.code ?? null,
                  message: res.error.message ?? null,
                  details: res.error.details ?? null,
                  hint: res.error.hint ?? null,
              }
            : null,
    }
}

interface ErrorLike {
    name?: string
    message?: string
    status?: number | string
    statusCode?: number | string
    code?: string
}

function errorOf(error: unknown) {
    if (!error) return null
    const e = error as ErrorLike
    return {
        name: e.name ?? null,
        message: e.message ?? null,
        status: e.status ?? null,
        statusCode: e.statusCode ?? null,
        code: e.code ?? null,
    }
}

/** An answer of Auth or Storage : the data, and the error's name, message, status and code. */
export function result(res: { data?: unknown; error: unknown }) {
    return { data: res.data ?? null, error: errorOf(res.error) }
}

/** A plain HTTP answer : status, the named headers, the body as JSON when it is JSON. */
export async function http(response: Response, headers: string[] = []) {
    const text = await response.text()
    let body: unknown = text
    try {
        body = JSON.parse(text)
    } catch {
        // Not JSON : kept as text.
    }
    const picked: Record<string, string | null> = {}
    for (const name of headers) picked[name] = response.headers.get(name)
    return { status: response.status, headers: picked, body }
}
