// Shared by the functions : CORS headers, the answer to a preflight, JSON answers.

export const corsHeaders: Record<string, string> = {
    'Access-Control-Allow-Origin': '*',
    'Access-Control-Allow-Headers': 'authorization, x-client-info, apikey, content-type, x-signature',
    'Access-Control-Allow-Methods': 'GET, POST, OPTIONS',
}

/** The answer to a CORS preflight, or null when the request is not one. */
export function preflight(req: Request): Response | null {
    return req.method === 'OPTIONS' ? new Response('ok', { headers: corsHeaders }) : null
}

export function json(body: unknown, status = 200): Response {
    return new Response(JSON.stringify(body), {
        status,
        headers: { ...corsHeaders, 'Content-Type': 'application/json' },
    })
}
