// Group rest : the PostgREST grammar through supabase-js (/rest/v1).
// Run with the secret key, which bypasses the policies : the policies are the rls group's.
import { beforeAll, describe, expect, it } from 'vitest'
import { makeClient } from '../src/client'
import { board, openTasks, overview } from '../src/services/tasks'
import { adminClient, loose } from './support/clients'
import { env } from './support/env'
import { type Fixtures, resetFixtures } from './support/fixtures'
import { golden, useNames } from './support/golden'
import { rest } from './support/shapes'

let fx: Fixtures
let db: ReturnType<typeof loose>

beforeAll(async () => {
    fx = await resetFixtures()
    useNames(fx.known)
    db = loose(adminClient())
})

// Runs the query, records (or checks) its answer, and hands it back for the test's own checks.
async function check<T extends Parameters<typeof rest>[0]>(name: string, query: PromiseLike<T>): Promise<T> {
    const res = await query
    golden(name, rest(res))
    return res
}

describe('select', () => {
    it('all columns in order', async () => {
        const res = await check('labels all columns', db.from('labels').select('*').order('id'))
        expect(res.data).toHaveLength(4)
    })

    it('aliases, casts and JSON paths', async () => {
        await check(
            'aliases casts json paths',
            db
                .from('tasks')
                .select('id, name:title, priority_text:priority::text, points:metadata->points, label:metadata->>label')
                .order('id'),
        )
    })

    it('many-to-one', async () => {
        await check('task with its project', db.from('tasks').select('id, title, project:projects(name)').order('id'))
    })

    it('one-to-many with a count', async () => {
        await check('projects with task counts', db.from('projects').select('name, tasks(count)').order('id'))
    })

    it('many-to-many through a junction table', async () => {
        await check(
            'tasks with labels',
            db.from('tasks').select('title, labels(name)').order('id').order('name', { referencedTable: 'labels' }),
        )
    })

    it('two foreign keys to one table, named by hints', async () => {
        await check(
            'assignee and creator',
            db
                .from('tasks')
                .select(
                    'title, assignee:profiles!tasks_assignee_id_fkey(username), creator:profiles!tasks_created_by_fkey(username)',
                )
                .order('id'),
        )
    })

    it('inner join filtered on the embedded table', async () => {
        await check(
            'inner join filter',
            db.from('tasks').select('title, projects!inner(name)').eq('projects.name', 'Telescope').order('id'),
        )
    })

    it('embedded rows filtered, without inner', async () => {
        await check(
            'embedded filter',
            db.from('projects').select('name, tasks(title)').eq('tasks.status', 'done').order('id'),
        )
    })

    it('spread of an embedded table', async () => {
        await check('spread', db.from('tasks').select('title, ...projects(project_name:name)').order('id'))
    })

    it('order and limit inside an embedded table', async () => {
        await check(
            'embedded order and limit',
            db
                .from('projects')
                .select('name, tasks(title)')
                .order('id')
                .order('title', { referencedTable: 'tasks', ascending: false })
                .limit(1, { referencedTable: 'tasks' }),
        )
    })

    it('the app board (typed client)', async () => {
        await check('app board', board(adminClient()))
        await check('app open tasks', openTasks(adminClient()))
    })
})

describe('filters', () => {
    const tasks = () => db.from('tasks').select('id, title')

    it('comparisons', async () => {
        await check('gte lt neq', tasks().gte('priority', 2).lt('priority', 5).neq('status', 'done').order('id'))
    })
    it('like, ilike, like any', async () => {
        await check('like', tasks().like('title', '%launch%').order('id'))
        await check('ilike', tasks().ilike('title', '%LAUNCH%').order('id'))
        await check('like any of', tasks().likeAnyOf('title', ['%pad%', '%mirror%']).order('id'))
    })
    it('is null, in', async () => {
        await check('is null', tasks().is('assignee_id', null).order('id'))
        await check('in', tasks().in('status', ['todo', 'doing']).order('id'))
    })
    it('arrays : contains, contained by, overlaps', async () => {
        await check('array contains', tasks().contains('tags', ['urgent']).order('id'))
        await check('array contained by', tasks().containedBy('tags', ['docs', 'infra']).order('id'))
        await check('array overlaps', tasks().overlaps('tags', ['bug', 'docs']).order('id'))
    })
    it('ranges', async () => {
        await check('range overlaps', tasks().overlaps('estimate', '[4,6)').order('id'))
        await check('range adjacent', tasks().rangeAdjacent('estimate', '[1,3)').order('id'))
        await check('range strictly left', tasks().rangeLt('estimate', '[4,10)').order('id'))
        await check('range not extending right', tasks().rangeLte('estimate', '[1,6)').order('id'))
    })
    it('JSON', async () => {
        await check('jsonb contains', tasks().contains('metadata', { points: 5 }).order('id'))
        await check('json path filter', tasks().filter('metadata->>label', 'eq', 'hot').order('id'))
    })
    it('full-text search', async () => {
        await check('text search websearch', tasks().textSearch('search', 'launch pad', { type: 'websearch', config: 'english' }))
        await check('text search plain', tasks().textSearch('search', 'mirror polishing', { type: 'plain', config: 'english' }))
        await check('text search phrase', tasks().textSearch('search', 'fuel valve', { type: 'phrase', config: 'english' }))
    })
    it('match, not, or', async () => {
        await check('match', tasks().match({ status: 'todo', priority: 2 }).order('id'))
        await check('not eq', tasks().not('status', 'eq', 'done').order('id'))
        await check('not contains', tasks().not('tags', 'cs', '{urgent}').order('id'))
        await check('or', tasks().or('status.eq.done,priority.eq.1').order('id'))
        await check('or with and', tasks().or('and(status.eq.todo,priority.gte.3),title.ilike.*mirror*').order('id'))
    })
})

describe('modifiers', () => {
    it('order with nulls first', async () => {
        await check(
            'nulls first',
            db.from('tasks').select('title, due_on').order('due_on', { ascending: true, nullsFirst: true }).order('id'),
        )
    })
    it('range with an exact count', async () => {
        const res = await check(
            'range and count',
            db.from('tasks').select('id, title', { count: 'exact' }).order('id').range(1, 2),
        )
        expect(res.count).toBe(6)
    })
    it('head : the count alone', async () => {
        await check('head count', db.from('tasks').select('*', { count: 'exact', head: true }))
    })
    it('single and maybe single', async () => {
        await check('single', db.from('tasks').select('title, status').eq('title', 'Polish the mirror').single())
        await check('maybe single none', db.from('tasks').select('title').eq('title', 'Nothing').maybeSingle())
    })
    it('CSV', async () => {
        await check('csv', db.from('tasks').select('id, title, status').order('id').limit(3).csv())
    })
    it('another schema and a view', async () => {
        await check('reporting schema', db.schema('reporting').from('team_stats').select('*').order('task_count'))
        await check('view', overview(adminClient()))
    })
    it('the legacy anon key still works', async () => {
        if (!env.legacyAnonKey) return
        await check('legacy anon key', loose(makeClient(env.apiUrl, env.legacyAnonKey)).from('labels').select('name').order('id'))
    })
})

describe('writes', () => {
    it('insert one and read it back', async () => {
        const res = await check(
            'insert one',
            db.from('labels').insert({ name: 'design', color: '#ff00ff' }).select().single(),
        )
        expect(res.status).toBe(201)
    })
    it('insert many', async () => {
        await check(
            'insert many',
            db
                .from('labels')
                .insert([
                    { name: 'research', color: '#00ffff' },
                    { name: 'ops', color: '#ffff00' },
                ])
                .select('name, color'),
        )
    })
    it('insert with defaults, and with a count but no rows back', async () => {
        await check('insert defaults', db.from('public_posts').insert({ title: 'Draft 2', body: 'Later' }).select('title, published').single())
        await check('insert count only', db.from('public_posts').insert({ title: 'Draft 3', body: 'Later' }, { count: 'exact' }))
    })
    it('upsert : merge, then ignore duplicates', async () => {
        await check('upsert merge', db.from('labels').upsert({ name: 'design', color: '#000000' }, { onConflict: 'name' }).select('name, color'))
        await check(
            'upsert ignore duplicates',
            db.from('labels').upsert({ name: 'design', color: '#ffffff' }, { onConflict: 'name', ignoreDuplicates: true }).select('name, color'),
        )
    })
    it('update with filters', async () => {
        await check('update', db.from('labels').update({ color: '#123456' }).eq('name', 'design').select('name, color'))
        await check('update nothing', db.from('labels').update({ color: '#654321' }).eq('name', 'nothing').select('name'))
        await check('update no return', db.from('labels').update({ color: '#abcdef' }).eq('name', 'design'))
    })
    it('delete with filters', async () => {
        const res = await db.from('labels').delete().in('name', ['design', 'research', 'ops']).select('name')
        golden('delete', rest({ ...res, data: [...(res.data ?? [])].sort((a, b) => a.name.localeCompare(b.name)) }))
        await check('delete no return', db.from('public_posts').delete().like('title', 'Draft %'))
    })
})

describe('aggregate functions', () => {
    it('of every row, and by group', async () => {
        await check('aggregates of all rows', db.from('tasks').select('count(), priority.sum(), average:priority.avg(), priority.min(), highest:priority.max()'))
        await check('aggregates by status', db.from('tasks').select('status, count(), priority.sum()').order('status'))
        await check('aggregates with a filter and a cast', db.from('tasks').select('archived, average:priority.avg()::int').gte('priority', 2).order('archived'))
        await check('aggregates of a JSON path', db.from('tasks').select('points:metadata->points.max()'))
    })
    it('in an embedded table', async () => {
        await check('aggregates in a one-to-many', db.from('projects').select('name, tasks(count(), priority.sum())').order('id'))
        await check('aggregates by a joined column', db.from('tasks').select('...projects(project:name), count()').order('projects(name)'))
    })
    it('which are not there', async () => {
        await check('aggregate of an unknown column', db.from('tasks').select('nope.sum()'))
    })
})

describe('what protects the rows', () => {
    it('a write without a filter is refused', async () => {
        await check('update everything', db.from('labels').update({ color: '#000000' }))
        await check('delete everything', db.from('labels').delete())
        await check('labels are still there', db.from('labels').select('name').order('id'))
    })
    it('a filter on a table which is not embedded is refused', async () => {
        await check('filter of another table', db.from('tasks').select('title').eq('projects.name', 'Launch site'))
    })
    it('a column which is missing takes its default', async () => {
        const rows = [
            { team_id: fx.teams.rocket, name: 'With default' },
            { team_id: fx.teams.rocket, name: 'Archived', archived: true },
        ]
        await check('missing takes the default', db.from('projects').insert(rows, { defaultToNull: false }).select('name, archived'))
        await db.from('projects').delete().in('name', rows.map((row) => row.name))
    })
})

describe('errors', () => {
    it('constraints', async () => {
        await check('unique violation', db.from('labels').insert({ name: 'bug', color: '#000000' }))
        await check('not null violation', db.from('tasks').insert({ project_id: fx.projects.launch, team_id: fx.teams.rocket, created_by: fx.users.alice }))
        await check('foreign key violation', db.from('task_labels').insert({ task_id: fx.tasks.pad, label_id: 999 }))
        await check(
            'check violation',
            db.from('tasks').insert({ project_id: fx.projects.launch, team_id: fx.teams.rocket, created_by: fx.users.alice, title: 'Too urgent', priority: 9 }),
        )
        await check(
            'generated column',
            db.from('tasks').insert({ project_id: fx.projects.launch, team_id: fx.teams.rocket, created_by: fx.users.alice, title: 'x', search: 'x' }),
        )
    })
    it('bad requests', async () => {
        await check('invalid uuid', db.from('tasks').select('id').eq('team_id', 'not-a-uuid'))
        await check('unknown column', db.from('tasks').select('nope'))
        await check('unknown table', db.from('nope').select('*'))
        await check('insert unknown column', db.from('labels').insert({ name: 'x', color: '#000000', nope: 1 }))
        await check('unknown operator', db.from('tasks').select('id').filter('priority', 'nope', 1))
        await check('ambiguous embedding', db.from('tasks').select('title, profiles(username)'))
        await check('single with many rows', db.from('tasks').select('id').single())
    })
})
