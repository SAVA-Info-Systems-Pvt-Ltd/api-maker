// Group functions : /functions/v1 : Deno.serve and export default { fetch }, verify_jwt on and off, CORS, a user's token
// passed on, @supabase/server with the secret key, a signed webhook, a database webhook (pg_net), errors.
import { createHmac } from 'node:crypto'
import { beforeAll, describe, expect, it } from 'vitest'
import { hello, taskDigest } from '../src/services/functions'
import { comment } from '../src/services/tasks'
import { adminClient, anonClient, loose, signIn } from './support/clients'
import { env, functionsUrl } from './support/env'
import { type Fixtures, USERS, resetFixtures } from './support/fixtures'
import { golden, useNames } from './support/golden'
import { http } from './support/shapes'
import { eventually, received } from './support/wait'

let fx: Fixtures

beforeAll(async () => {
    fx = await resetFixtures()
    useNames(fx.known)
})

/** An error of functions.invoke : its name, and the status and body of the answer behind it. */
async function invokeError(error: unknown) {
    if (!error) return null
    const e = error as { name?: string; message?: string; context?: Response }
    return { name: e.name ?? null, message: e.message ?? null, answer: e.context ? await http(e.context) : null }
}

describe('hello (no JWT)', () => {
    it('POST through supabase-js', async () => {
        const { data, error } = await hello(anonClient(), 'TeamBoard')
        expect(error).toBeNull()
        golden('invoke', { data, error: await invokeError(error) })
    })

    it('GET with a query', async () => {
        golden('get', await http(await fetch(`${functionsUrl}/hello?name=Query`, { headers: { apikey: env.publicKey } })))
    })

    it('CORS preflight', async () => {
        const answer = await fetch(`${functionsUrl}/hello`, {
            method: 'OPTIONS',
            headers: {
                Origin: 'http://localhost:3000',
                'Access-Control-Request-Method': 'POST',
                'Access-Control-Request-Headers': 'authorization, content-type',
            },
        })
        golden('preflight', await http(answer, ['access-control-allow-origin', 'access-control-allow-methods', 'access-control-allow-headers']))
    })

    it('an error the function answers', async () => {
        const { data, error } = await anonClient().functions.invoke('hello', { body: { fail: true } })
        golden('function error', { data, error: await invokeError(error) })
    })

    it('a function that does not exist', async () => {
        const { error } = await anonClient().functions.invoke('no-such-function')
        const said = await invokeError(error)
        // (What follows the first sentence tells what to do with the command line of Supabase.)
        if (said?.answer && typeof said.answer.body === 'string') said.answer.body = said.answer.body.split('. ')[0]
        golden('unknown function', { error: said })
    })
})

describe('task-digest (verify_jwt)', () => {
    it("runs with the caller's token, so the policies apply", async () => {
        const alice = await signIn(USERS.alice.email)
        const carol = await signIn(USERS.carol.email)
        golden('digest of alice', await taskDigest(alice.client).then(async (res) => ({ data: res.data, error: await invokeError(res.error) })))
        golden('digest of carol', await taskDigest(carol.client).then(async (res) => ({ data: res.data, error: await invokeError(res.error) })))
    })

    it('refused without a user', async () => {
        golden('digest without user', await http(await fetch(`${functionsUrl}/task-digest`, { method: 'POST', headers: { apikey: env.publicKey } })))
    })
})

describe('admin-report (@supabase/server, secret key)', () => {
    it('with the secret key', async () => {
        golden('report', await http(await fetch(`${functionsUrl}/admin-report`, { method: 'POST', headers: { apikey: env.secretKey } })))
    })

    it('refused with the publishable key', async () => {
        golden('report with publishable key', await http(await fetch(`${functionsUrl}/admin-report`, { method: 'POST', headers: { apikey: env.publicKey } })))
    })
})

describe('signed-webhook (raw body)', () => {
    const body = JSON.stringify({ type: 'invoice.paid', id: 'inv_001', amount: 4200 })
    const signature = createHmac('sha256', env.signingSecret).update(body).digest('hex')

    it('a good signature', async () => {
        const answer = await fetch(`${functionsUrl}/signed-webhook`, {
            method: 'POST',
            headers: { apikey: env.publicKey, 'Content-Type': 'application/json', 'x-signature': signature },
            body,
        })
        golden('valid signature', await http(answer))
    })

    it('a wrong signature', async () => {
        const answer = await fetch(`${functionsUrl}/signed-webhook`, {
            method: 'POST',
            headers: { apikey: env.publicKey, 'Content-Type': 'application/json', 'x-signature': 'f'.repeat(64) },
            body,
        })
        golden('invalid signature', await http(answer))
    })
})

describe('on-comment (database webhook through pg_net)', () => {
    it('a comment written by a user reaches the function, which writes activity', async () => {
        const bob = await signIn(USERS.bob.email)
        const made = await comment(bob.client, fx.tasks.pad, fx.users.bob, 'Webhook, please.')
        expect(made.error).toBeNull()
        // The activity of this comment : a delivery of a comment of an earlier file may still come after the reset,
        // with the same id (the reset starts the ids again) : its text tells them apart.
        const commentId = String(made.data?.id)
        const rows = await eventually(
            'activity written by on-comment',
            async () => {
                const { data } = await loose(adminClient())
                    .from('activity')
                    .select('kind, actor_id, team_id, details')
                    .eq('kind', 'comment_webhook')
                    .eq('details->>comment_id', commentId)
                    .eq('details->>body', 'Webhook, please.')
                return data && data.length > 0 ? data : null
            },
            20_000,
        )
        golden('webhook activity', rows)
    })

    it('refused without the shared secret', async () => {
        const answer = await fetch(`${functionsUrl}/on-comment`, {
            method: 'POST',
            headers: { apikey: env.publicKey, 'Content-Type': 'application/json' },
            body: JSON.stringify({ type: 'INSERT', table: 'comments', record: {} }),
        })
        golden('webhook without secret', await http(answer))
    })
})

describe('live (what the runtime itself does)', () => {
    const ask = (what: string) => fetch(`${functionsUrl}/live?what=${what}`, { headers: { apikey: env.publicKey } })

    it('an answer comes as it is made', async () => {
        const answer = await ask('events')
        const reader = answer.body!.getReader()
        const decoder = new TextDecoder()
        const pieces: { text: string; at: number }[] = []
        for (let piece = await reader.read(); !piece.done; piece = await reader.read()) pieces.push({ text: decoder.decode(piece.value), at: Date.now() })
        golden('events', { status: answer.status, type: answer.headers.get('content-type'), text: pieces.map((piece) => piece.text).join('') })
        // The first event was here long before the last one was made.
        expect(pieces.at(-1)!.at - pieces[0].at).toBeGreaterThan(300)
    })

    it('a WebSocket', async () => {
        const socket = new WebSocket(`${functionsUrl.replace('http', 'ws')}/live?what=socket`)
        const heard: string[] = []
        socket.onmessage = (event) => heard.push(String(event.data))
        await new Promise((open, failed) => {
            socket.onopen = open
            socket.onerror = failed
        })
        for (const word of ['one', 'two', 'three']) socket.send(word)
        await received('what the socket says back', heard, 3)
        socket.close()
        golden('socket', heard)
    })

    it('a file beside the code', async () => {
        golden('file', await http(await ask('file')))
    })

    it('a task after the answer', async () => {
        golden('accepted', await http(await ask('later&word=done')))
        const rows = await eventually('what the task wrote', async () => {
            const { data } = await loose(adminClient()).from('activity').select('kind, details').eq('kind', 'after_the_answer')
            return data && data.length > 0 ? data : null
        })
        golden('after the answer', rows)
    })
})
