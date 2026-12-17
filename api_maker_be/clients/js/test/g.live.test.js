// `g` on a real engine : the engine of a project folder (AM_TEST_G_PROJECT, an api_maker folder), inside this process
// as an app runs it (AM_ENGINE_LIBRARY the library of the engine, AM_ENGINE_ADDON its addon when it is not next to it).
// A table of its own is made and dropped : public.am_g_live_js.
//     AM_TEST_G_PROJECT=/path/to/api_maker AM_ENGINE_LIBRARY=/path/to/libam_engine.so node --test test/g.live.test.js
import assert from 'node:assert/strict'
import path from 'node:path'
import { after, before, test } from 'node:test'
import { ObjectId, createG } from '../src/g-node.js'

const PROJECT = process.env.AM_TEST_G_PROJECT
const skip = !PROJECT && 'AM_TEST_G_PROJECT names no api_maker folder'
// A table made while the engine runs : its primary key is named, the engine has not read the table yet.
const TABLE = { instance: 'supabase', database: 'postgres', collection: 'public.am_g_live_js' }
const BY_ID = { ...TABLE, primaryKey: 'id' }
const g = PROJECT ? createG({ project: path.resolve(PROJECT), engine: 'local' }) : null

/** Plain SQL, as the code of the project sends it. */
const sql = (text, values = []) => g.sys.system.executeQuery({ instance: 'supabase', database: 'postgres', query: { text, values } })

before(async () => {
    if (skip) return
    await sql('drop table if exists public.am_g_live_js')
    await sql(`create table public.am_g_live_js (
        id bigint generated always as identity primary key,
        name text not null,
        qty integer not null default 0,
        tags text[] not null default '{}',
        data jsonb,
        made_at timestamptz not null default now()
    )`)
})

after(async () => {
    if (!skip) await sql('drop table if exists public.am_g_live_js')
})

test('rows are written, read, changed and removed as the code of the project does it', { skip }, async () => {
    const one = await g.sys.db.gen.saveSingleOrMultipleGen({ ...TABLE, saveData: { name: 'pen', qty: 2, tags: ['blue'], data: { at: 'desk' } } })
    assert.equal(one[0].name, 'pen')
    assert.ok(one[0].made_at instanceof Date, 'a date of a row is a Date')
    const many = await g.sys.db.gen.saveSingleOrMultipleGen({ ...TABLE, saveData: [{ name: 'ink', qty: 5 }, { name: 'pad', qty: 1 }] })
    assert.deepEqual(many.map(row => row.name), ['ink', 'pad'])
    const found = await g.sys.db.gen.getAllGen({ ...TABLE, queryParams: { find: { qty: { $gte: 2 } }, sort: 'name', select: 'name,qty' } })
    assert.deepEqual(found, [{ name: 'ink', qty: 5 }, { name: 'pen', qty: 2 }])
    const byId = await g.sys.db.gen.getByIdGen({ ...BY_ID, id: one[0].id })
    assert.deepEqual(byId.data, { at: 'desk' })
    await g.sys.db.gen.updateByIdGen({ ...BY_ID, id: one[0].id, updateData: { qty: 3 } })
    assert.equal((await g.sys.db.gen.getByIdGen({ ...BY_ID, id: one[0].id })).qty, 3)
    assert.equal(await g.sys.db.gen.countGen({ ...TABLE, find: { qty: { $lt: 5 } } }), 2)
    const whole = await g.sys.db.gen.getAllGen({ ...TABLE, queryParams: { getTotalCount: true, limit: 1 } }, true)
    assert.equal(whole.success, true)
    assert.equal(whole.data.length, 1)
    await g.sys.db.gen.removeByIdGen({ ...BY_ID, id: one[0].id })
    await g.sys.db.gen.removeByQueryGen({ ...TABLE, find: { name: 'pad' } })
    assert.deepEqual((await g.sys.db.gen.getAllGen({ ...TABLE })).map(row => row.name), ['ink'])
})

test('a table without a schema of API Maker answers its schema calls with an error, thrown as a list', { skip }, async () => {
    await assert.rejects(g.sys.db.getAll({ ...TABLE }), errors => {
        assert.ok(Array.isArray(errors))
        assert.equal(errors[0].code, 400)
        assert.match(errors[0].message, /Schema is not defined/)
        return true
    })
    await assert.rejects(g.sys.db.gen.getAllGen({ ...TABLE, collection: 'public.am_g_nothing' }), errors => /does not exist/.test(errors[0].message))
})

test('thousands of rows go through a stream in bunches, each row handed over in its order', { skip }, async () => {
    await sql('truncate public.am_g_live_js')
    await sql(`insert into public.am_g_live_js (name, qty) select 'row ' || n, n from generate_series(1, 2500) n`)
    let count = 0
    let last = 0
    let dates = 0
    await g.sys.db.gen.queryByStreamGen({ ...TABLE, find: { qty: { $gte: 1 } }, sort: 'qty' }, async row => {
        count += 1
        assert.ok(row.qty > last)
        last = row.qty
        if (row.made_at instanceof Date) dates += 1
    })
    assert.equal(count, 2500)
    assert.equal(dates, 2500)
    let taken = 0
    await assert.rejects(
        g.sys.db.gen.getAllByStreamGen({ ...TABLE }, () => {
            taken += 1
            if (taken === 10) throw new Error('enough')
        }),
        /enough/,
    )
    assert.equal(taken, 10)
    // The engine took the stop : the next call is answered.
    assert.ok((await g.sys.db.gen.countGen({ ...TABLE })) >= 2500)
})

test('the system calls : SQL, encryption, locks, events, the meta of a table', { skip }, async () => {
    const [row] = await sql('select $1::int + 1 as n, now() as at', [41])
    assert.equal(row.n, 42)
    assert.ok(row.at instanceof Date)
    const sealed = await g.sys.system.encrypt({ secret: 'pen', when: new Date(0) })
    assert.deepEqual(await g.sys.system.decrypt(sealed), { secret: 'pen', when: '1970-01-01T00:00:00.000Z' })
    assert.match(await g.sys.system.hash('pen'), /^[0-9a-f]{64}$/)
    const lock = await g.sys.system.getLock({ name: 'am-g-live-js', ttlSeconds: 30 })
    assert.equal(typeof lock.token, 'string')
    assert.equal(await g.sys.system.releaseLock(lock), true)
    // An event the project has not made : the system API says so.
    await assert.rejects(g.sys.system.emitEventWS('am-g-live-js', { at: new Date() }), errors => /WebSocket event not found/.test(errors[0].message))
    const [meta] = await g.sys.system.getTableMeta([{ ...TABLE }])
    assert.ok(meta.some(column => column.name === 'made_at'))
})

test('the keys of the cache are set, read and removed', { skip }, async () => {
    await g.sys.cache.setKey('am-g-live-js', 'kept', 60)
    assert.equal(await g.sys.cache.getKey('am-g-live-js'), 'kept')
    assert.deepEqual(await g.sys.cache.getKey(['am-g-live-js', 'am-g-live-js-none']), ['kept', null])
    assert.equal(await g.sys.cache.removeKey('am-g-live-js'), true)
    assert.equal(await g.sys.cache.getKey('am-g-live-js'), null)
})

test('calls run side by side, on the engine of this process', { skip }, async () => {
    const counts = await Promise.all(Array.from({ length: 25 }, () => g.sys.db.gen.countGen({ ...TABLE })))
    assert.equal(new Set(counts).size, 1)
    assert.deepEqual(await g.engine(), { api: null, attached: true, inProcess: true })
    assert.equal(new ObjectId('65a1b2c3d4e5f60718293a4b').toString(), '65a1b2c3d4e5f60718293a4b')
})
