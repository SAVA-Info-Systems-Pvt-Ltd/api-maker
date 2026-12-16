// Shadow mode : Supabase answers the app ; each read is tried on the engine too, and what differs is told to it.
//     node --test test/shadow.test.js
import assert from 'node:assert/strict'
import { createServer } from 'node:http'
import { chmodSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'
import * as client from '../src/index.js'
import { firstDifference, isRead, roleOfKey, shadowFetch } from '../src/shadow.js'

const made = []
after(() => {
    for (const close of made) close()
})

/** A server of the test : its address, and the requests it got. */
async function serve(answer) {
    const got = []
    const server = createServer((request, response) => {
        let body = ''
        request.on('data', (piece) => (body += piece))
        request.on('end', () => {
            got.push({ method: request.method, url: request.url, headers: request.headers, body })
            const [status, headers, text] = answer(request, body)
            response.writeHead(status, headers)
            response.end(text)
        })
    })
    await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve))
    made.push(() => server.close())
    return { url: `http://127.0.0.1:${server.address().port}`, got }
}

const json = (status, value, more = {}) => [status, { 'content-type': 'application/json', ...more }, JSON.stringify(value)]

test('the first difference of two answers is named', () => {
    assert.equal(firstDifference([{ id: 1, title: 'a' }], [{ title: 'a', id: 1 }]), null, 'keys in another order are the same')
    assert.equal(firstDifference([{ id: 1, title: 'a' }], [{ id: 1, title: 'b' }]), '$[0].title')
    assert.equal(firstDifference([1, 2], [1]), '$.length')
    assert.equal(firstDifference({ a: { b: 1 } }, { a: {} }), '$.a.b')
    assert.equal(firstDifference('x', 'y'), '$')
    assert.ok(isRead('GET', '/rest/v1/tasks') && isRead('HEAD', '/rest/v1/tasks'))
    assert.ok(!isRead('POST', '/rest/v1/tasks') && !isRead('GET', '/auth/v1/user'))
    assert.equal(roleOfKey('sb_publishable_x'), 'anon')
    assert.equal(roleOfKey('sb_secret_x'), 'service_role')
    const legacy = `x.${Buffer.from(JSON.stringify({ role: 'anon' })).toString('base64url')}.y`
    assert.equal(roleOfKey(legacy), 'anon')
    assert.equal(roleOfKey('nonsense'), null)
})

test('a read is answered by Supabase, tried on the engine, and a difference is told', async () => {
    const supabase = await serve((request) => json(200, [{ id: 1, title: 'from Supabase' }], { 'content-range': '0-0/1' }))
    const engine = await serve((request) =>
        request.url.startsWith('/am/v1/shadow') ? [204, {}, ''] : json(200, [{ id: 1, title: 'from the engine' }], { 'content-range': '0-0/1' }),
    )
    const pending = []
    const fetchOf = shadowFetch(globalThis.fetch, { api: engine.url, keys: { publishable: 'sb_publishable_engine' } }, 'sb_publishable_supabase', (p) => pending.push(p))
    const answer = await fetchOf(`${supabase.url}/rest/v1/tasks?select=*`, { headers: { apikey: 'sb_publishable_supabase', authorization: 'Bearer sb_publishable_supabase' } })
    assert.deepEqual(await answer.json(), [{ id: 1, title: 'from Supabase' }], 'the app gets what Supabase said')
    await Promise.all(pending)
    const tried = engine.got.find((got) => got.url.startsWith('/rest/v1/tasks'))
    assert.equal(tried.headers.apikey, 'sb_publishable_engine', 'the engine is asked with its own key of the same role')
    assert.equal(tried.headers.authorization, 'Bearer sb_publishable_engine')
    const told = engine.got.find((got) => got.url === '/am/v1/shadow')
    assert.deepEqual(JSON.parse(told.body), {
        method: 'GET', path: '/rest/v1/tasks', query: 'select=*', status: { supabase: 200, engine: 200 }, difference: '$[0].title', role: 'anon',
    })
})

test('the same answers tell nothing ; a write is not tried ; an engine which is down changes nothing for the app', async () => {
    const supabase = await serve(() => json(201, [{ id: 1 }]))
    const engine = await serve((request) => (request.url.startsWith('/am/v1/shadow') ? [204, {}, ''] : json(201, [{ id: 1 }])))
    const pending = []
    const fetchOf = shadowFetch(globalThis.fetch, { api: engine.url, keys: {} }, 'k', (p) => pending.push(p))
    await fetchOf(`${supabase.url}/rest/v1/tasks`, { headers: { apikey: 'k' } })
    await fetchOf(`${supabase.url}/rest/v1/tasks`, { method: 'POST', headers: { apikey: 'k' }, body: '{}' })
    await Promise.all(pending)
    assert.equal(engine.got.filter((got) => got.url === '/am/v1/shadow').length, 0)
    assert.equal(engine.got.filter((got) => got.method === 'POST').length, 0, 'a write goes to Supabase only')
    const down = shadowFetch(globalThis.fetch, { api: 'http://127.0.0.1:9', keys: {} }, 'k', (p) => pending.push(p))
    const answer = await down(`${supabase.url}/rest/v1/tasks`, { headers: { apikey: 'k' } })
    assert.equal(answer.status, 201)
    await Promise.all(pending)
})

test('API_MAKER_SHADOW=1 gives supabase-js on Supabase, with the engine of the folder beside it', async () => {
    const root = mkdtempSync(path.join(tmpdir(), 'am-shadow-'))
    made.push(() => rmSync(root, { recursive: true, force: true }))
    mkdirSync(path.join(root, 'api_maker'))
    writeFileSync(path.join(root, 'api_maker', 'config.toml'), '[project]\nname = "demo"\n')
    const supabase = await serve(() => json(200, [{ id: 1, done: false }]))
    const engine = await serve((request) => (request.url.startsWith('/am/v1/shadow') ? [204, {}, ''] : json(200, [{ id: 1, done: true }])))
    const program = path.join(root, 'api_maker_be')
    writeFileSync(program, `#!/bin/sh\necho '{"pid": 7, "api": "${engine.url}", "keys": {"publishable": "sb_publishable_engine"}}'\n`)
    chmodSync(program, 0o755)
    const before = { ...process.env }
    process.env.AM_ENGINE_PATH = program
    process.env.API_MAKER_SHADOW = '1'
    try {
        const supabaseClient = client.createClient(supabase.url, 'sb_publishable_supabase', { apiMaker: { project: path.join(root, 'api_maker') } })
        assert.equal(supabaseClient.supabaseUrl, supabase.url, 'the app stays on Supabase')
        const { data } = await supabaseClient.from('todos').select('*')
        assert.deepEqual(data, [{ id: 1, done: false }])
        for (let wait = 0; wait < 50 && !engine.got.some((got) => got.url === '/am/v1/shadow'); wait++) {
            await new Promise((resolve) => setTimeout(resolve, 20))
        }
        const told = JSON.parse(engine.got.find((got) => got.url === '/am/v1/shadow').body)
        assert.equal(told.difference, '$[0].done')
    } finally {
        process.env = before
    }
})
