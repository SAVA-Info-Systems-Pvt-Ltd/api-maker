// Called by the database for each new comment (trigger comments_notify_webhook, pg_net).
// Checks the shared secret, then writes an activity row with the secret key (npm: import).
import { createClient } from 'npm:@supabase/supabase-js@2'
import { secretKey } from '../_shared/keys.ts'

Deno.serve(async (req) => {
    if (req.headers.get('x-webhook-secret') !== Deno.env.get('WEBHOOK_SECRET')) {
        return Response.json({ error: 'Wrong webhook secret' }, { status: 401 })
    }
    const event = await req.json()
    const comment = event.record as { id: number; task_id: number; author_id: string; body: string }

    const db = createClient(Deno.env.get('SUPABASE_URL')!, secretKey(), {
        auth: { persistSession: false, autoRefreshToken: false },
    })
    const { data: task } = await db.from('tasks').select('team_id').eq('id', comment.task_id).maybeSingle()
    const { error } = await db.from('activity').insert({
        team_id: task?.team_id ?? null,
        actor_id: comment.author_id,
        kind: 'comment_webhook',
        details: { comment_id: comment.id, task_id: comment.task_id, body: comment.body },
    })
    if (error) return Response.json({ error: error.message }, { status: 500 })
    return Response.json({ ok: true })
})
