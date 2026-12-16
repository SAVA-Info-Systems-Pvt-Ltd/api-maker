// What only the runtime itself can do : an answer which comes in pieces, a WebSocket, a file beside the code, a task which
// goes on after the answer.
import { createClient } from 'npm:@supabase/supabase-js@2'
import { secretKey } from '../_shared/keys.ts'

const pause = (ms: number) => new Promise((done) => setTimeout(done, ms))

/** Three events, a quarter of a second apart (server-sent events). */
function events(): Response {
    const encoder = new TextEncoder()
    const body = new ReadableStream({
        async start(to) {
            for (const step of ['ready', 'steady', 'go']) {
                to.enqueue(encoder.encode(`event: step\ndata: ${step}\n\n`))
                await pause(250)
            }
            to.close()
        },
    })
    return new Response(body, { headers: { 'content-type': 'text/event-stream', 'cache-control': 'no-cache' } })
}

/** Says back what it hears. */
function socket(req: Request): Response {
    const { socket, response } = Deno.upgradeWebSocket(req)
    socket.onmessage = (event) => socket.send(`heard ${event.data}`)
    return response
}

/** Written once the caller has its answer. */
async function noted(word: string) {
    await pause(300)
    const db = createClient(Deno.env.get('SUPABASE_URL')!, secretKey())
    await db.from('activity').insert({ kind: 'after_the_answer', details: { word } })
}

Deno.serve(async (req) => {
    const asked = new URL(req.url).searchParams
    switch (asked.get('what')) {
        case 'events':
            return events()
        case 'socket':
            return socket(req)
        case 'file':
            return new Response(await Deno.readTextFile(new URL('./note.txt', import.meta.url)))
        case 'later':
            EdgeRuntime.waitUntil(noted(asked.get('word') ?? ''))
            return Response.json({ accepted: true }, { status: 202 })
        default:
            return Response.json({ what: ['events', 'socket', 'file', 'later'] }, { status: 400 })
    }
})

declare const EdgeRuntime: { waitUntil(task: Promise<unknown>): void }
