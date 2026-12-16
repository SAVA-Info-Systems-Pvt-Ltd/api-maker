// A webhook signed with HMAC-SHA256 of its raw body (header x-signature, hex), as payment providers send them.
const encoder = new TextEncoder()

async function hmacHex(secret: string, body: string): Promise<string> {
    const key = await crypto.subtle.importKey('raw', encoder.encode(secret), { name: 'HMAC', hash: 'SHA-256' }, false, [
        'sign',
    ])
    const signature = await crypto.subtle.sign('HMAC', key, encoder.encode(body))
    return Array.from(new Uint8Array(signature), (byte) => byte.toString(16).padStart(2, '0')).join('')
}

/** Compares in a time that does not depend on where the texts differ. */
function sameText(a: string, b: string): boolean {
    if (a.length !== b.length) return false
    let difference = 0
    for (let i = 0; i < a.length; i++) difference |= a.charCodeAt(i) ^ b.charCodeAt(i)
    return difference === 0
}

Deno.serve(async (req) => {
    if (req.method !== 'POST') {
        return Response.json({ error: 'POST only' }, { status: 405 })
    }
    const raw = await req.text()
    const expected = await hmacHex(Deno.env.get('SIGNING_SECRET') ?? '', raw)
    if (!sameText(req.headers.get('x-signature') ?? '', expected)) {
        return Response.json({ valid: false }, { status: 401 })
    }
    const event = JSON.parse(raw) as { type?: string }
    return Response.json({ valid: true, event: event.type ?? null, bytes: encoder.encode(raw).length })
})
