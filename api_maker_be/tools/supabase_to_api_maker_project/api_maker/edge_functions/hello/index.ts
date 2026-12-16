// No JWT needed (verify_jwt is false in config.jsonc). Deno.serve, GET and POST, a deliberate error.
import { json, preflight } from '../_shared/cors.ts'

Deno.serve(async (req) => {
    const early = preflight(req)
    if (early) return early

    const url = new URL(req.url)
    let body: Record<string, unknown> = {}
    if (req.method === 'POST') {
        body = await req.json().catch(() => ({}))
    }
    if (body.fail === true) {
        return json({ error: 'You asked for an error' }, 400)
    }
    const name = String(body.name ?? url.searchParams.get('name') ?? 'world')
    return json({ message: `Hello ${name}!`, method: req.method })
})
