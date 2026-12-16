import type {
    RealtimeChannel,
    RealtimePostgresChangesFilter,
    RealtimePostgresChangesPayload,
} from '@supabase/supabase-js'
import type { TeamBoardClient } from '../client'
import type { Database } from '../database.types'

type Task = Database['public']['Tables']['tasks']['Row']
type Event = 'INSERT' | 'UPDATE' | 'DELETE'

/** How long the server may take to say the changes of a table reach a channel. */
const CHANGES_READY_MS = 20_000

/**
 * Changes of a team's tasks, as the database makes them. Resolves once the server says the changes reach the channel :
 * its `system` message "Subscribed to PostgreSQL", which comes after the channel is subscribed. A change made before
 * that message may be missed.
 */
export function watchTasks(
    db: TeamBoardClient,
    teamId: string,
    event: Event,
    onChange: (payload: RealtimePostgresChangesPayload<Task>) => void,
): Promise<RealtimeChannel> {
    // One event at a time ; typed as the '*' listener, whose payload covers the three.
    const filter = {
        event,
        schema: 'public',
        table: 'tasks',
        filter: `team_id=eq.${teamId}`,
    } as unknown as RealtimePostgresChangesFilter<'*'>
    const channel = db.channel(`tasks-${event.toLowerCase()}-${teamId}`).on<Task>('postgres_changes', filter, onChange)
    const ready = new Promise<void>((resolve, reject) => {
        const late = setTimeout(() => reject(new Error('The server never said the changes reach the channel')), CHANGES_READY_MS)
        channel.on('system', {}, (message: { extension?: string; status?: string; message?: string }) => {
            if (message?.extension !== 'postgres_changes') return
            clearTimeout(late)
            if (message.status === 'ok') resolve()
            else reject(new Error(message.message ?? 'The changes do not reach the channel'))
        })
    })
    return subscribed(channel).then(async (joined) => {
        await ready
        return joined
    })
}

/** A channel subscribed : resolves with it, or rejects with the status the server gave. */
export function subscribed(channel: RealtimeChannel): Promise<RealtimeChannel> {
    return new Promise((resolve, reject) => {
        channel.subscribe((status, error) => {
            const state = String(status)
            if (state === 'SUBSCRIBED') resolve(channel)
            else if (state === 'CHANNEL_ERROR' || state === 'TIMED_OUT' || state === 'CLOSED') {
                reject(Object.assign(new Error(error?.message ?? state), { status: state }))
            }
        })
    })
}
