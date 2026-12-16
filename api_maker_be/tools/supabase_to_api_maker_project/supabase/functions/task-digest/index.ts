// A signed-in user only (verify_jwt = true). supabase-js from JSR, with the caller's JWT : policies apply.
import { createClient } from 'jsr:@supabase/supabase-js@2'
import { json, preflight } from '../_shared/cors.ts'
import { publishableKey } from '../_shared/keys.ts'

Deno.serve(async (req) => {
    const early = preflight(req)
    if (early) return early

    const authorization = req.headers.get('Authorization') ?? ''
    const db = createClient(Deno.env.get('SUPABASE_URL')!, publishableKey(), {
        global: { headers: { Authorization: authorization } },
        auth: { persistSession: false, autoRefreshToken: false },
    })

    const { data: userData, error: userError } = await db.auth.getUser(authorization.replace(/^Bearer /i, ''))
    if (userError || !userData.user) {
        return json({ error: 'Sign in first' }, 401)
    }

    const { data, error } = await db.from('tasks').select('status').order('id')
    if (error) return json({ error: error.message }, 500)

    const byStatus: Record<string, number> = {}
    for (const row of data) byStatus[row.status] = (byStatus[row.status] ?? 0) + 1
    return json({ user: userData.user.email, total: data.length, by_status: byStatus })
})
