// The data every test file starts from, made again before each file through the APIs (as an app would) :
// no file depends on what another one did, whatever order they run in.
//
//   Users  alice (owner of Rocket), bob (member of Rocket), carol (owner of Comet), dave (no team), erin (admin).
//   Rocket : project "Launch site" (tasks pad, checklist, valve), project "Old ideas" (archived task paint).
//   Comet  : project "Telescope" (tasks mirror, guide).
import type { TeamBoardClient } from '../../src/client'
import { PASSWORD, adminClient, anonClient } from './clients'
import { clearMail } from './mail'
import { settings } from './settings'

export type UserName = 'alice' | 'bob' | 'carol' | 'dave' | 'erin'

export const USERS: Record<UserName, { email: string; username: string; fullName: string }> = {
    alice: { email: 'alice@example.com', username: 'alice', fullName: 'Alice Ames' },
    bob: { email: 'bob@example.com', username: 'bob', fullName: 'Bob Brown' },
    carol: { email: 'carol@example.com', username: 'carol', fullName: 'Carol Cruz' },
    dave: { email: 'dave@example.com', username: 'dave', fullName: 'Dave Dunn' },
    erin: { email: 'erin@example.com', username: 'erin', fullName: 'Erin Eze' },
}

export interface Fixtures {
    users: Record<UserName, string>
    teams: { rocket: string; comet: string }
    projects: { launch: number; oldIdeas: number; telescope: number }
    tasks: { pad: number; checklist: number; valve: number; paint: number; mirror: number; guide: number }
    /** Ids and the marks the golden answers show for them. */
    known: Map<string, string>
}

interface Answer {
    data: unknown
    error: { message: string } | null
}

/** What an answer which worked holds : the data of the branch of its type without an error. */
type DataOf<A extends Answer> = NonNullable<Extract<A, { error: null }>['data']>

/** The data of an answer which worked ; an answer which failed stops the setup. */
async function must<A extends Answer>(what: string, pending: PromiseLike<A>): Promise<DataOf<A>> {
    const { data, error } = await pending
    if (error) throw new Error(`${what} : ${error.message}`)
    return data as DataOf<A>
}

const BUCKETS = ['avatars', 'attachments']

/** The buckets of the settings (storage.buckets of config.jsonc) : made at each start with their files, left as they are. */
const OF_THE_SETTINGS = Object.keys(settings.storage.buckets ?? {})

/** Every file of a bucket, folders walked. */
async function filesOf(db: TeamBoardClient, bucket: string, prefix = ''): Promise<string[]> {
    const entries = await must(`list ${bucket}/${prefix}`, db.storage.from(bucket).list(prefix, { limit: 1000 }))
    const files: string[] = []
    for (const entry of entries ?? []) {
        const path = `${prefix}${entry.name}`
        // A folder has no id.
        if (!entry.id) files.push(...(await filesOf(db, bucket, `${path}/`)))
        else files.push(path)
    }
    return files
}

async function emptyStorage(db: TeamBoardClient): Promise<void> {
    for (const bucket of BUCKETS) {
        const files = await filesOf(db, bucket)
        for (let at = 0; at < files.length; at += 100) {
            await must(`remove from ${bucket}`, db.storage.from(bucket).remove(files.slice(at, at + 100)))
        }
    }
    // A bucket the storage tests make and remove : gone even when a run stopped half way.
    const { data: buckets } = await db.storage.listBuckets()
    for (const bucket of buckets ?? []) {
        if (BUCKETS.includes(bucket.id) || OF_THE_SETTINGS.includes(bucket.id)) continue
        await db.storage.emptyBucket(bucket.id)
        await db.storage.deleteBucket(bucket.id)
    }
}

async function deleteAllUsers(db: TeamBoardClient): Promise<void> {
    for (;;) {
        const { data, error } = await db.auth.admin.listUsers({ page: 1, perPage: 1000 })
        if (error) throw new Error(`list users : ${error.message}`)
        if (data.users.length === 0) return
        for (const user of data.users) {
            const { error: deleteError } = await db.auth.admin.deleteUser(user.id)
            if (deleteError) throw new Error(`delete user ${user.email ?? user.id} : ${deleteError.message}`)
        }
    }
}

export async function resetFixtures(): Promise<Fixtures> {
    const db = adminClient()

    await emptyStorage(db)
    await must('reset_sample_data', db.rpc('reset_sample_data'))
    await deleteAllUsers(db)
    await clearMail()

    const users = {} as Record<UserName, string>
    for (const name of Object.keys(USERS) as UserName[]) {
        const user = USERS[name]
        const made = await must(
            `create user ${name}`,
            db.auth.admin.createUser({
                email: user.email,
                password: PASSWORD,
                email_confirm: true,
                user_metadata: { username: user.username, full_name: user.fullName },
            }),
        )
        if (!made.user) throw new Error(`create user ${name} : no user in the answer`)
        users[name] = made.user.id
    }
    await must('erin is an admin', db.from('profiles').update({ role: 'admin' }).eq('id', users.erin))
    // Supabase Auth (2.199) gives the first token after it starts an `aud` which is a list, and a text to every token
    // after it : one sign-in here, so every token a test sees is made the way all of them are.
    await must('a first sign-in', anonClient().auth.signInWithPassword({ email: USERS.dave.email, password: PASSWORD }))

    const rocket = await must(
        'team Rocket',
        db.from('teams').insert({ name: 'Rocket', slug: 'rocket', created_by: users.alice }).select('id').single(),
    )
    const comet = await must(
        'team Comet',
        db.from('teams').insert({ name: 'Comet', slug: 'comet', created_by: users.carol }).select('id').single(),
    )
    // One statement each : joined_at keeps their order.
    await must('alice owns Rocket', db.from('team_members').insert({ team_id: rocket.id, user_id: users.alice, role: 'owner' }))
    await must('bob in Rocket', db.from('team_members').insert({ team_id: rocket.id, user_id: users.bob, role: 'member' }))
    await must('carol owns Comet', db.from('team_members').insert({ team_id: comet.id, user_id: users.carol, role: 'owner' }))

    const project = (team: string, name: string, archived = false) =>
        must(`project ${name}`, db.from('projects').insert({ team_id: team, name, archived }).select('id').single())
    const launch = await project(rocket.id, 'Launch site')
    const oldIdeas = await project(rocket.id, 'Old ideas', true)
    const telescope = await project(comet.id, 'Telescope')

    const task = (row: {
        project_id: number
        team_id: string
        title: string
        description: string | null
        status: 'todo' | 'doing' | 'done'
        priority: number
        tags: string[]
        estimate: string | null
        metadata: Record<string, string | number>
        due_on: string | null
        assignee_id: string | null
        created_by: string
        archived?: boolean
    }) => must(`task ${row.title}`, db.from('tasks').insert(row).select('id').single())

    const pad = await task({
        project_id: launch.id,
        team_id: rocket.id,
        title: 'Build the launch pad',
        description: 'Concrete and steel for the pad',
        status: 'doing',
        priority: 1,
        tags: ['infra', 'urgent'],
        estimate: '[3,8)',
        metadata: { points: 5, label: 'big' },
        due_on: '2026-03-01',
        assignee_id: users.bob,
        created_by: users.alice,
    })
    const checklist = await task({
        project_id: launch.id,
        team_id: rocket.id,
        title: 'Write the launch checklist',
        description: 'Every step before the launch',
        status: 'todo',
        priority: 2,
        tags: ['docs'],
        estimate: '[1,3)',
        metadata: { points: 2 },
        due_on: '2026-02-10',
        assignee_id: users.alice,
        created_by: users.alice,
    })
    const valve = await task({
        project_id: launch.id,
        team_id: rocket.id,
        title: 'Fix the fuel valve bug',
        description: 'The valve leaks at low temperature',
        status: 'done',
        priority: 1,
        tags: ['bug', 'urgent'],
        estimate: '[2,5)',
        metadata: { points: 3, label: 'hot' },
        due_on: '2026-01-20',
        assignee_id: users.bob,
        created_by: users.bob,
    })
    const paint = await task({
        project_id: oldIdeas.id,
        team_id: rocket.id,
        title: 'Paint the rocket red',
        description: null,
        status: 'todo',
        priority: 5,
        tags: [],
        estimate: null,
        metadata: {},
        due_on: null,
        assignee_id: null,
        created_by: users.alice,
        archived: true,
    })
    const mirror = await task({
        project_id: telescope.id,
        team_id: comet.id,
        title: 'Polish the mirror',
        description: 'The mirror needs polishing before first light',
        status: 'doing',
        priority: 2,
        tags: ['infra'],
        estimate: '[5,13)',
        metadata: { points: 8 },
        due_on: '2026-04-15',
        assignee_id: users.carol,
        created_by: users.carol,
    })
    const guide = await task({
        project_id: telescope.id,
        team_id: comet.id,
        title: 'Write the observing guide',
        description: 'A guide for the night shifts',
        status: 'todo',
        priority: 3,
        tags: ['docs'],
        estimate: null,
        metadata: {},
        due_on: null,
        assignee_id: null,
        created_by: users.carol,
    })

    // Labels (seeded) : 1 bug, 2 feature, 3 docs, 4 urgent.
    await must(
        'task labels',
        db.from('task_labels').insert([
            { task_id: pad.id, label_id: 4 },
            { task_id: checklist.id, label_id: 3 },
            { task_id: valve.id, label_id: 1 },
            { task_id: valve.id, label_id: 4 },
            { task_id: mirror.id, label_id: 2 },
        ]),
    )
    for (const [taskId, author, body] of [
        [pad.id, users.bob, 'The concrete arrives on Monday.'],
        [pad.id, users.alice, 'Great, thanks!'],
        [mirror.id, users.carol, 'The polishing kit is ordered.'],
    ] as const) {
        await must(`comment ${body}`, db.from('comments').insert({ task_id: taskId, author_id: author, body }))
    }

    const known = new Map<string, string>()
    for (const name of Object.keys(users) as UserName[]) known.set(users[name], `<${name}>`)
    known.set(rocket.id, '<team:rocket>')
    known.set(comet.id, '<team:comet>')

    return {
        users,
        teams: { rocket: rocket.id, comet: comet.id },
        projects: { launch: launch.id, oldIdeas: oldIdeas.id, telescope: telescope.id },
        tasks: {
            pad: pad.id,
            checklist: checklist.id,
            valve: valve.id,
            paint: paint.id,
            mirror: mirror.id,
            guide: guide.id,
        },
        known,
    }
}
