// Group rls : what each kind of caller sees and may change, as the policies of supabase/migrations decide.
// These are the answers API Maker's pre hooks (converted from the policies) must give.
import { beforeAll, describe, it } from 'vitest'
import type { TeamBoardClient } from '../src/client'
import { addMember, leaveTeam } from '../src/services/teams'
import { comment, createTask, deleteTask, updateTask } from '../src/services/tasks'
import { anonClient, loose, signIn } from './support/clients'
import { type Fixtures, USERS, type UserName, resetFixtures } from './support/fixtures'
import { golden, useNames } from './support/golden'
import { rest } from './support/shapes'

let fx: Fixtures
const as: Record<UserName | 'anon', TeamBoardClient> = {} as Record<UserName | 'anon', TeamBoardClient>
const CALLERS = ['alice', 'bob', 'carol', 'dave', 'erin', 'anon'] as const

beforeAll(async () => {
    fx = await resetFixtures()
    useNames(fx.known)
    for (const name of Object.keys(USERS) as UserName[]) as[name] = (await signIn(USERS[name].email)).client
    as.anon = anonClient()
})

/** The reads of the matrix : one query per table, the same for every caller. */
const READS: Record<string, (db: ReturnType<typeof loose>) => PromiseLike<Parameters<typeof rest>[0]>> = {
    teams: (db) => db.from('teams').select('name, slug').order('name'),
    projects: (db) => db.from('projects').select('name, archived').order('id'),
    tasks: (db) => db.from('tasks').select('title, archived').order('id'),
    comments: (db) => db.from('comments').select('body').order('id'),
    'task labels': (db) => db.from('task_labels').select('task_id, label_id').order('task_id').order('label_id'),
    activity: (db) => db.from('activity').select('kind, details').like('kind', 'task_%').order('id'),
    profiles: (db) => db.from('profiles').select('username, role').order('username'),
    'public posts': (db) => db.from('public_posts').select('title').order('id'),
    labels: (db) => db.from('labels').select('name').order('id'),
    'task overview view': (db) => db.from('task_overview').select('title, project_name').order('id'),
    'team stats view': (db) => db.schema('reporting').from('team_stats').select('task_count, done_count').order('task_count'),
}

describe('reads', () => {
    for (const [table, read] of Object.entries(READS)) {
        it(table, async () => {
            for (const caller of CALLERS) golden(`${table} as ${caller}`, rest(await read(loose(as[caller]))))
        })
    }

    it('team members (sorted by team and user)', async () => {
        for (const caller of CALLERS) {
            const res = await loose(as[caller]).from('team_members').select('role, teams(name), profiles(username)')
            const rows = ((res.data ?? []) as unknown as { role: string; teams: { name: string }; profiles: { username: string } }[])
                .map((row) => ({ team: row.teams?.name, user: row.profiles?.username, role: row.role }))
                .sort((a, b) => `${a.team}/${a.user}`.localeCompare(`${b.team}/${b.user}`))
            golden(`team members as ${caller}`, rest({ ...res, data: rows }))
        }
    })
})

describe('tasks', () => {
    const newTask = (author: string, team: string, title: string) => ({
        project_id: team === fx.teams.rocket ? fx.projects.launch : fx.projects.telescope,
        team_id: team,
        title,
        created_by: author,
    })

    it('members add tasks to their teams, as themselves', async () => {
        golden('alice adds to rocket', rest(await createTask(as.alice, newTask(fx.users.alice, fx.teams.rocket, 'Order more fuel'))))
        golden('dave adds to rocket', rest(await createTask(as.dave, newTask(fx.users.dave, fx.teams.rocket, 'Not my team'))))
        golden('bob adds as alice', rest(await createTask(as.bob, newTask(fx.users.alice, fx.teams.rocket, 'Spoofed'))))
        golden('anon adds', rest(await createTask(as.anon, newTask(fx.users.alice, fx.teams.rocket, 'Visitor'))))
    })

    it('who may edit a task', async () => {
        golden('bob edits his task', rest(await updateTask(as.bob, fx.tasks.pad, { status: 'done' })))
        golden('carol edits a rocket task', rest(await updateTask(as.carol, fx.tasks.pad, { status: 'todo' })))
        golden('bob edits alice task', rest(await updateTask(as.bob, fx.tasks.checklist, { priority: 4 })))
        golden('alice moves a task out of her teams', rest(await updateTask(as.alice, fx.tasks.valve, { team_id: fx.teams.comet })))
    })

    it('only owners delete', async () => {
        golden('bob deletes', rest(await deleteTask(as.bob, fx.tasks.checklist)))
        golden('alice deletes', rest(await deleteTask(as.alice, fx.tasks.checklist)))
    })

    it('archived tasks : admins only (restrictive policy)', async () => {
        golden('archived as alice', rest(await loose(as.alice).from('tasks').select('title').eq('archived', true)))
        golden('archived as erin', rest(await loose(as.erin).from('tasks').select('title').eq('archived', true)))
    })
})

describe('comments', () => {
    it('members comment as themselves on tasks they see', async () => {
        golden('bob comments on pad', rest(await comment(as.bob, fx.tasks.pad, fx.users.bob, 'On it.')))
        golden('carol comments on pad', rest(await comment(as.carol, fx.tasks.pad, fx.users.carol, 'Hello')))
        golden('bob comments as alice', rest(await comment(as.bob, fx.tasks.pad, fx.users.alice, 'Spoofed')))
    })
})

describe('teams and members', () => {
    it('a team made by an insert, read back or not', async () => {
        // The insert passes WITH CHECK, but the new row fails the SELECT policy (dave is no member yet) :
        // with return=representation PostgreSQL refuses the whole insert.
        golden(
            'dave inserts a team and reads it back',
            rest(await loose(as.dave).from('teams').insert({ name: 'Dave Inc', slug: 'dave-inc', created_by: fx.users.dave }).select('name')),
        )
        golden(
            'dave inserts a team without reading it',
            rest(await loose(as.dave).from('teams').insert({ name: 'Dave Corp', slug: 'dave-corp', created_by: fx.users.dave })),
        )
    })

    it('owners and admins add members, members leave', async () => {
        golden('alice adds dave', rest(await addMember(as.alice, fx.teams.rocket, fx.users.dave)))
        golden('bob adds carol', rest(await addMember(as.bob, fx.teams.rocket, fx.users.carol)))
        golden('dave leaves', rest(await leaveTeam(as.dave, fx.teams.rocket, fx.users.dave)))
        golden('bob removes alice', rest(await leaveTeam(as.bob, fx.teams.rocket, fx.users.alice)))
    })

    it('only owners rename', async () => {
        golden('bob renames rocket', rest(await loose(as.bob).from('teams').update({ name: 'Bob Rocket' }).eq('id', fx.teams.rocket).select('name')))
        golden('alice renames rocket', rest(await loose(as.alice).from('teams').update({ name: 'Rocket One' }).eq('id', fx.teams.rocket).select('name')))
    })
})

describe('profiles, posts, labels', () => {
    it('users change only their own profile', async () => {
        golden('bob edits alice profile', rest(await loose(as.bob).from('profiles').update({ full_name: 'Not Alice' }).eq('id', fx.users.alice).select('full_name')))
        golden('bob edits his profile', rest(await loose(as.bob).from('profiles').update({ full_name: 'Robert Brown' }).eq('id', fx.users.bob).select('full_name')))
    })

    it('admins write posts and labels, others cannot', async () => {
        golden('anon writes a post', rest(await loose(as.anon).from('public_posts').insert({ title: 'Spam', body: 'Spam', published: true })))
        golden('bob writes a post', rest(await loose(as.bob).from('public_posts').insert({ title: 'Mine', body: 'Mine', published: true }).select('title')))
        golden('erin writes a post', rest(await loose(as.erin).from('public_posts').insert({ title: 'News', body: 'News', published: true }).select('title')))
        golden('bob adds a label', rest(await loose(as.bob).from('labels').insert({ name: 'chore', color: '#cccccc' }).select('name')))
        golden('erin adds a label', rest(await loose(as.erin).from('labels').insert({ name: 'chore', color: '#cccccc' }).select('name')))
    })
})
