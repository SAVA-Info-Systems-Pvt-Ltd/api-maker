import type { TeamBoardClient } from '../client'

export function hello(db: TeamBoardClient, name: string) {
    return db.functions.invoke<{ message: string; method: string }>('hello', { body: { name } })
}

/** Counts of the caller's tasks, made by an Edge Function with the caller's token. */
export function taskDigest(db: TeamBoardClient) {
    return db.functions.invoke<{ user: string; total: number; by_status: Record<string, number> }>('task-digest', {
        method: 'POST',
    })
}
