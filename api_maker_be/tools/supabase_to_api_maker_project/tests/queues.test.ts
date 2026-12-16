// Group queues : Supabase Queues (pgmq) through the functions of pgmq_public, as supabase-js calls them : send, read,
// pop, archive, delete, a batch ; who may (grants and row level security). The ids of the messages go on from run to
// run : the suite records what each answer says of them, never the ids themselves.
import { beforeAll, describe, expect, it } from 'vitest'
import { archiveJob, deleteJob, popJob, readJobs, sendJob, sendJobs } from '../src/services/jobs'
import { adminClient, anonClient, signIn } from './support/clients'
import { type Fixtures, USERS, resetFixtures } from './support/fixtures'
import { golden, useNames } from './support/golden'

let fx: Fixtures

beforeAll(async () => {
    fx = await resetFixtures()
    useNames(fx.known)
})

interface Answer {
    status: number
    data: unknown
    error: { code?: string; message?: string } | null
}

/** An answer without the ids of the messages : how many there are, what each message holds, whether an archive or a
 * delete found its message. */
function shown(answer: Answer) {
    const rows = Array.isArray(answer.data) ? answer.data : answer.data === null ? [] : [answer.data]
    return {
        status: answer.status,
        error: answer.error ? { code: answer.error.code ?? null, message: answer.error.message ?? null } : null,
        count: rows.length,
        rows: rows.map((row: any) => {
            if (row !== null && typeof row === 'object') return { message: row.message ?? null, read_ct: row.read_ct ?? null }
            // An id : the type alone. A boolean (archive, delete) : itself.
            return typeof row === 'boolean' ? row : typeof row
        }),
    }
}

describe('a queue of jobs', () => {
    it('a member sends, reads, archives and deletes jobs', async () => {
        const alice = await signIn(USERS.alice.email)
        const sent = await sendJob(alice.client, { kind: 'mail', task: fx.tasks.pad })
        golden('send', shown(sent))
        const [id] = sent.data as number[]
        expect(typeof id).toBe('number')
        golden('send a batch', shown(await sendJobs(alice.client, [{ kind: 'thumbnail', n: 1 }, { kind: 'thumbnail', n: 2 }])))

        // A read hides what it read : the next read gives the next jobs.
        const first = await readJobs(alice.client, 1, 60)
        golden('read one', shown(first))
        expect((first.data as any[])[0].msg_id).toBe(id)
        golden('read the next one', shown(await readJobs(alice.client, 1, 60)))

        golden('archive', shown(await archiveJob(alice.client, id)))
        golden('archive again', shown(await archiveJob(alice.client, id)))
        // The one job nobody read : pop takes it.
        golden('pop', shown(await popJob(alice.client)))
        golden('pop an empty queue', shown(await popJob(alice.client)))
        golden('delete the read one', shown(await deleteJob(alice.client, id + 1)))
        golden('delete it again', shown(await deleteJob(alice.client, id + 1)))
    })

    it('a delay hides a job until its time', async () => {
        const db = adminClient()
        await sendJob(db, { kind: 'later' }, 120)
        golden('read before its time', shown(await readJobs(db, 5, 30)))
    })
})

describe('who may use the queue', () => {
    it('a visitor may not ; the server may', async () => {
        golden('send as a visitor', shown(await sendJob(anonClient(), { kind: 'spam' })))
        golden('read as a visitor', shown(await readJobs(anonClient(), 1, 0)))
        golden('send as the server', shown(await sendJob(adminClient(), { kind: 'from the server' })))
    })

    it('a queue which is not there', async () => {
        const db = adminClient() as any
        golden('send to no queue', shown(await db.schema('pgmq_public').rpc('send', { queue_name: 'no_such_queue', message: {} })))
    })
})
