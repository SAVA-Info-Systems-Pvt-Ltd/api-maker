// Group realtime : /realtime/v1 through supabase-js : database changes (with the subscriber's policies), broadcast
// (client, REST, database), presence, private channels.
import type { RealtimeChannel, RealtimePostgresChangesPayload } from '@supabase/supabase-js'
import { afterEach, beforeAll, describe, expect, it } from 'vitest'
import { subscribed, watchTasks } from '../src/services/live'
import { announce } from '../src/services/teams'
import { createTask, deleteTask, updateTask } from '../src/services/tasks'
import { type SignedIn, signIn } from './support/clients'
import { env } from './support/env'
import { type Fixtures, USERS, resetFixtures } from './support/fixtures'
import { golden, useNames } from './support/golden'
import { eventually, received, sleep } from './support/wait'

let fx: Fixtures
let alice: SignedIn
let bob: SignedIn
let carol: SignedIn

/** How long a subscription to database changes takes to be in place after SUBSCRIBED. */
const SETTLE_MS = 1_500
/** How long the suite waits to be sure nothing arrives. */
const SILENCE_MS = 3_000

beforeAll(async () => {
    fx = await resetFixtures()
    useNames(fx.known)
    alice = await signIn(USERS.alice.email)
    bob = await signIn(USERS.bob.email)
    carol = await signIn(USERS.carol.email)
})

afterEach(async () => {
    for (const user of [alice, bob, carol]) await user.client.removeAllChannels()
})

const newTask = (title: string) => ({
    project_id: fx.projects.launch,
    team_id: fx.teams.rocket,
    title,
    created_by: fx.users.bob,
})

/** The row of a change : the new one, else the old one (a delete). */
function rowOf(payload: RealtimePostgresChangesPayload<Record<string, unknown>>): Record<string, unknown> {
    const row = payload.new as Record<string, unknown>
    return row && Object.keys(row).length > 0 ? row : (payload.old as Record<string, unknown>)
}

// The changes the setup made (the fixtures' own inserts) can still be on their way when a test subscribes : each test
// keeps the changes of the row it changed, and nothing else.
describe('database changes', () => {
    it('an insert reaches a member', async () => {
        const events: unknown[] = []
        await watchTasks(alice.client, fx.teams.rocket, 'INSERT', (payload) => {
            if (rowOf(payload).title === 'Check the weather') events.push(payload)
        })
        await sleep(SETTLE_MS)
        await createTask(bob.client, newTask('Check the weather'))
        await received('insert event', events)
        golden('insert', events[0])
    })

    it('an update carries the old row (replica identity full)', async () => {
        const events: unknown[] = []
        await watchTasks(alice.client, fx.teams.rocket, 'UPDATE', (payload) => {
            if (rowOf(payload).id === fx.tasks.pad) events.push(payload)
        })
        await sleep(SETTLE_MS)
        await updateTask(bob.client, fx.tasks.pad, { status: 'done' })
        await received('update event', events)
        golden('update', events[0])
    })

    it('a delete', async () => {
        const events: unknown[] = []
        await watchTasks(alice.client, fx.teams.rocket, 'DELETE', (payload) => {
            if (rowOf(payload).id === fx.tasks.checklist) events.push(payload)
        })
        await sleep(SETTLE_MS)
        await deleteTask(alice.client, fx.tasks.checklist)
        await received('delete event', events)
        golden('delete', events[0])
    })

    it('nothing reaches a caller the policies hide the row from', async () => {
        const events: unknown[] = []
        await watchTasks(carol.client, fx.teams.rocket, 'INSERT', (payload) => {
            if (rowOf(payload).title === 'Secret plans') events.push(payload)
        })
        await sleep(SETTLE_MS)
        await createTask(bob.client, newTask('Secret plans'))
        await sleep(SILENCE_MS)
        golden('hidden insert', { received: events.length })
    })
})

describe('broadcast', () => {
    it('from a client, with an acknowledgement', async () => {
        const heard: unknown[] = []
        await subscribed(bob.client.channel('room:rocket-lobby').on('broadcast', { event: 'cursor' }, (message) => heard.push(message)))
        const room = await subscribed(alice.client.channel('room:rocket-lobby', { config: { broadcast: { self: false, ack: true } } }))
        const sent = await room.send({ type: 'broadcast', event: 'cursor', payload: { x: 10, y: 20 } })
        await received('cursor', heard)
        golden('client broadcast', { sent, heard: heard[0] })
    })

    it('from the REST endpoint', async () => {
        const heard: unknown[] = []
        await subscribed(bob.client.channel('room:rocket-news').on('broadcast', { event: 'notice' }, (message) => heard.push(message)))
        const answer = await fetch(`${env.apiUrl}/realtime/v1/api/broadcast`, {
            method: 'POST',
            headers: { apikey: env.secretKey, 'Content-Type': 'application/json' },
            body: JSON.stringify({ messages: [{ topic: 'room:rocket-news', event: 'notice', payload: { text: 'From the server' } }] }),
        })
        await received('notice', heard)
        golden('rest broadcast', { status: answer.status, heard: heard[0] })
    })
})

describe('presence', () => {
    it('both users are in the state', async () => {
        const join = async (user: SignedIn, key: string): Promise<RealtimeChannel> => {
            const channel = await subscribed(user.client.channel('presence:rocket', { config: { presence: { key } } }))
            await channel.track({ user: key, status: 'online' })
            return channel
        }
        const aliceRoom = await join(alice, 'alice')
        await join(bob, 'bob')
        const state = await eventually('presence of both', async () => {
            const now = aliceRoom.presenceState()
            return Object.keys(now).length >= 2 ? now : null
        })
        const sorted = Object.fromEntries(Object.keys(state).sort().map((key) => [key, state[key]]))
        golden('presence state', sorted)
    })
})

describe('private channels', () => {
    it('members talk on their team channel', async () => {
        const heard: unknown[] = []
        const topic = `team:${fx.teams.rocket}`
        await subscribed(bob.client.channel(topic, { config: { private: true } }).on('broadcast', { event: 'plan' }, (message) => heard.push(message)))
        const room = await subscribed(alice.client.channel(topic, { config: { private: true, broadcast: { ack: true } } }))
        const sent = await room.send({ type: 'broadcast', event: 'plan', payload: { text: 'Launch at noon' } })
        await received('plan', heard)
        golden('private broadcast', { sent, heard: heard[0] })
    })

    it('a caller who is no member is refused', async () => {
        const refused = await subscribed(carol.client.channel(`team:${fx.teams.rocket}`, { config: { private: true } })).then(
            () => ({ status: 'SUBSCRIBED', message: null as string | null }),
            (error: Error & { status?: string }) => ({ status: error.status ?? 'ERROR', message: error.message }),
        )
        expect(refused.status).not.toBe('SUBSCRIBED')
        golden('private refused', refused)
    })

    it('the database broadcasts to the team channel (realtime.send)', async () => {
        const heard: unknown[] = []
        await subscribed(
            alice.client
                .channel(`team:${fx.teams.rocket}`, { config: { private: true } })
                .on('broadcast', { event: 'announcement' }, (message) => heard.push(message)),
        )
        const sent = await announce(bob.client, fx.teams.rocket, 'Launch moved to Friday')
        expect(sent.error).toBeNull()
        await received('announcement', heard)
        golden('database broadcast', heard[0])
    })
})
