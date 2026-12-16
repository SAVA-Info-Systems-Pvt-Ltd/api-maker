// The jobs of the tasks : a queue of Supabase Queues (pgmq), reached through the functions of pgmq_public.
import type { TeamBoardClient } from '../client'

const QUEUE = 'task_jobs'

/** The functions of the queues, without the types of the database (pgmq_public is not in database.types.ts). */
function queues(db: TeamBoardClient) {
    return (db as unknown as { schema: (name: string) => { rpc: (fn: string, args: object) => any } }).schema('pgmq_public')
}

/** Sends a job : the id of its message. */
export function sendJob(db: TeamBoardClient, job: object, delaySeconds = 0) {
    return queues(db).rpc('send', { queue_name: QUEUE, message: job, sleep_seconds: delaySeconds })
}

/** Sends several jobs at once. */
export function sendJobs(db: TeamBoardClient, jobs: object[]) {
    return queues(db).rpc('send_batch', { queue_name: QUEUE, messages: jobs, sleep_seconds: 0 })
}

/** Reads jobs : they stay in the queue, hidden from the next reads for `hideSeconds`. */
export function readJobs(db: TeamBoardClient, count: number, hideSeconds = 30) {
    return queues(db).rpc('read', { queue_name: QUEUE, sleep_seconds: hideSeconds, n: count })
}

/** Takes the next job : read and removed at once. */
export function popJob(db: TeamBoardClient) {
    return queues(db).rpc('pop', { queue_name: QUEUE })
}

/** A job done : kept in the archive. */
export function archiveJob(db: TeamBoardClient, id: number) {
    return queues(db).rpc('archive', { queue_name: QUEUE, message_id: id })
}

/** A job dropped : removed. */
export function deleteJob(db: TeamBoardClient, id: number) {
    return queues(db).rpc('delete', { queue_name: QUEUE, message_id: id })
}
