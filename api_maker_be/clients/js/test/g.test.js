// Tests of `g` : what a call sends and what it gives (the values of the runner of JavaScript, the errors it throws),
// streams, how the engine is found, and that the calls, the types and the enums are the ones of the engine's runner.
// A fake engine answers here ; test/g.live.test.js runs the same calls on a real one.
//     node --test test/g.test.js
import assert from 'node:assert/strict'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'
import { fileURLToPath } from 'node:url'
import { CACHE_METHODS, DB_METHODS, STREAM_METHODS, SYSTEM_METHODS } from '../src/calls.js'
import { createG as createRemoteG, ObjectId } from '../src/g.js'
import { createG } from '../src/g-node.js'
import * as enums from '../src/types.js'
import { dec, enc } from '../src/values.js'

const HERE = path.dirname(fileURLToPath(import.meta.url))
const ROOT = path.resolve(HERE, '..', '..', '..')
const RUNNER = path.join(ROOT, 'crates', 'am-sandbox', 'assets', 'javascript')
const made = []
const servers = []
after(() => {
    for (const folder of made) rmSync(folder, { recursive: true, force: true })
    for (const server of servers) server.close()
})

function folder() {
    const made_ = mkdtempSync(path.join(tmpdir(), 'am-g-'))
    made.push(made_)
    return made_
}

/**
 * A fake engine : `answer(call, args, request)` says what each call is answered (an object : `{ ok, … }` as JSON ;
 * a list of texts : lines of a stream ; `{ status, text }` : that).
 */
async function engine(answer) {
    const asked = []
    const server = createServer((request, response) => {
        let body = ''
        request.on('data', chunk => (body += chunk))
        request.on('end', async () => {
            const call = request.url.replace('/am/v1/sys/', '')
            const args = body ? JSON.parse(body) : []
            asked.push({ call, args, headers: request.headers, method: request.method, url: request.url })
            const said = await answer(call, args, request)
            if (Array.isArray(said)) {
                response.writeHead(200, { 'content-type': 'application/x-ndjson; charset=utf-8' })
                for (const line of said) {
                    if (response.destroyed) return
                    response.write(`${line}\n`)
                    await new Promise(resolve => setTimeout(resolve, 2))
                }
                response.end()
            } else if (said && typeof said.status === 'number') {
                response.writeHead(said.status, { 'content-type': 'text/html' })
                response.end(said.text ?? '')
            } else {
                response.writeHead(said.ok ? 200 : (said.errors?.[0]?.code ?? 500), { 'content-type': 'application/json' })
                response.end(JSON.stringify(said))
            }
        })
    })
    servers.push(server)
    await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
    const url = `http://127.0.0.1:${server.address().port}`
    return { url, asked, server }
}

/** `g` of a fake engine, named by its URL and a key (the engine of a folder is never looked for). */
function remote(url, more = {}) {
    return createRemoteG({ url, key: 'sb_secret_test', env: { SUPABASE_URL: undefined, SUPABASE_SECRET_KEY: undefined }, ...more })
}

test('nothing is reached before the first call, which posts its arguments to /am/v1/sys/<call>', async () => {
    const fake = await engine(() => ({ ok: true, value: [{ id: 1 }] }))
    const g = remote(fake.url)
    assert.equal(fake.asked.length, 0)
    const where = { instance: 'supabase', database: 'postgres', collection: 'public.notes', queryParams: { limit: 2 } }
    assert.deepEqual(await g.sys.db.gen.getAllGen(where), [{ id: 1 }])
    const [call] = fake.asked
    assert.equal(call.method, 'POST')
    assert.equal(call.url, '/am/v1/sys/db.gen.getAllGen')
    assert.deepEqual(call.args, [where])
    assert.equal(call.headers.apikey, 'sb_secret_test')
    assert.equal(call.headers['x-am-values'], 'tagged')
    assert.equal(call.headers['content-type'], 'application/json')
    assert.equal(call.headers.authorization, undefined, 'the key alone : no token of a user')
    await g.sys.db.getById({ instance: 'i', database: 'd', collection: 'c', id: 5 }, true)
    assert.deepEqual(fake.asked[1].args, [{ instance: 'i', database: 'd', collection: 'c', id: 5 }, true], 'getFullResponse goes as it is')
    assert.deepEqual(await g.engine(), { api: fake.url, attached: false, inProcess: false })
})

test('the values keep their kinds both ways, as the runner of JavaScript has them', async () => {
    const fake = await engine((_call, args) => ({ ok: true, value: args[0] }))
    const g = remote(fake.url)
    const sent = {
        at: new Date(Date.UTC(2026, 11, 17)),
        bytes: Buffer.from('héllo'),
        id: new ObjectId('65a1b2c3d4e5f60718293a4b'),
        big: 2n ** 70n,
        none: undefined,
        nan: Number.NaN,
        far: Number.POSITIVE_INFINITY,
        pattern: /^a.c$/gi,
        nested: [{ when: new Date(0) }],
        $am: 'a key of the code',
    }
    const wire = enc(sent)
    assert.deepEqual(wire.v.at, { $am: 'd', v: Date.UTC(2026, 11, 17) })
    assert.deepEqual(wire.v.id, { $am: 'o', v: '65a1b2c3d4e5f60718293a4b' })
    assert.equal(wire.$am, 'w', 'an object with the key $am is wrapped')
    const back = await g.sys.system.hash(sent)
    assert.ok(back.at instanceof Date && back.at.getTime() === sent.at.getTime())
    assert.ok(Buffer.isBuffer(back.bytes) && back.bytes.toString() === 'héllo')
    assert.ok(back.id instanceof ObjectId && back.id.equals('65a1b2c3d4e5f60718293a4b'))
    assert.equal(back.big, 2n ** 70n)
    assert.ok('none' in back && back.none === undefined, 'undefined stays a key')
    assert.ok(Number.isNaN(back.nan) && back.far === Number.POSITIVE_INFINITY)
    assert.equal(back.pattern.source, '^a.c$')
    assert.equal(back.pattern.flags, 'gi')
    assert.ok(back.nested[0].when instanceof Date)
    assert.equal(back.$am, 'a key of the code')
    assert.equal(dec({ $am: 'u' }), undefined)
    assert.equal(dec({ $am: 'x', k: 'Decimal128', v: '1.5' }), '1.5')
    assert.deepEqual(enc({ _bsontype: 'Decimal128', toString: () => '2.5' }), { $am: 'x', k: 'Decimal128', v: '2.5' })
})

test('a call which fails throws the list of its errors, as in the code of API Maker', async () => {
    const fake = await engine(call =>
        call === 'db.getAll'
            ? { ok: false, errors: [{ code: 400, message: "Schema is not defined for this collection 'public.notes'." }] }
            : { status: 404, text: '<html>Not Found</html>' },
    )
    const g = remote(fake.url)
    await assert.rejects(g.sys.db.getAll({ instance: 'supabase' }), errors => {
        assert.ok(Array.isArray(errors))
        assert.equal(errors[0].code, 400)
        assert.match(errors[0].message, /Schema is not defined/)
        // Its reason is there as in any error, and no key of the list.
        assert.match(errors.message, /^Schema is not defined/)
        assert.equal(`${errors}`, errors.message)
        assert.deepEqual(Object.keys(errors), ['0'])
        return true
    })
    await assert.rejects(g.sys.cache.getKey('k'), errors => {
        assert.equal(errors[0].code, 404)
        assert.match(errors[0].message, /does not answer the calls of g \(HTTP 404\) : it needs API Maker 4\.7 or newer/)
        return true
    })
})

test('an engine which does not answer is a list of errors too', async () => {
    const fake = await engine(() => ({ ok: true }))
    fake.server.close()
    await new Promise(resolve => setTimeout(resolve, 20))
    await assert.rejects(remote(fake.url).sys.system.getSecret('x'), errors => {
        assert.equal(errors[0].code, 503)
        assert.match(errors[0].message, /did not answer/)
        return true
    })
})

test('a lock is given back by its token', async () => {
    const fake = await engine(() => ({ ok: true, value: true }))
    const g = remote(fake.url)
    await g.sys.system.releaseLock({ token: 'lock-1', name: 'orders' })
    await g.sys.system.releaseLock('lock-2')
    // Any other call sends its arguments as they are.
    await g.sys.system.getLock({ name: 'orders', ttlSeconds: 30 })
    assert.deepEqual(fake.asked.map(call => call.args[0]), ['lock-1', 'lock-2', { name: 'orders', ttlSeconds: 30 }])
})

test('the rows of a stream reach the function one by one, each awaited before the next', async () => {
    const lines = [
        JSON.stringify({ rows: [{ id: 1, at: { $am: 'd', v: 0 } }, { id: 2 }] }),
        JSON.stringify({ to: { $am: 'u' }, rows: [{ id: 3 }] }),
        JSON.stringify({ done: { ok: true, value: { $am: 'u' } } }),
    ]
    const fake = await engine(() => lines)
    const g = remote(fake.url)
    const seen = []
    let running = 0
    await g.sys.db.gen.queryByStreamGen({ instance: 'i', find: { id: { $gt: 0 } } }, async row => {
        running += 1
        assert.equal(running, 1, 'one row at a time')
        await new Promise(resolve => setTimeout(resolve, 3))
        seen.push(row.id)
        if (row.id === 1) assert.ok(row.at instanceof Date)
        running -= 1
    })
    assert.deepEqual(seen, [1, 2, 3])
    assert.deepEqual(fake.asked[0].args, [{ instance: 'i', find: { id: { $gt: 0 } } }], 'the function stays here')
    assert.equal(fake.asked[0].url, '/am/v1/sys/db.gen.queryByStreamGen')
})

test('a stream which fails, before or after its first rows, throws its errors', async () => {
    const failing = await engine(call =>
        call === 'db.getAllByStream'
            ? { ok: false, errors: [{ code: 404, message: 'No table' }] }
            : [JSON.stringify({ rows: [{ id: 1 }] }), JSON.stringify({ done: { ok: false, errors: [{ code: 500, message: 'The connection broke' }] } })],
    )
    const g = remote(failing.url)
    await assert.rejects(g.sys.db.getAllByStream({ instance: 'i' }, () => {}), errors => errors[0].message === 'No table')
    const seen = []
    await assert.rejects(g.sys.db.queryByStream({ instance: 'i' }, row => seen.push(row.id)), errors => errors[0].message === 'The connection broke')
    assert.deepEqual(seen, [1])
    await assert.rejects(g.sys.db.queryByStream({ instance: 'i' }), errors => /takes a query and a function/.test(errors[0].message))
    const cut = await engine(() => [JSON.stringify({ rows: [{ id: 1 }] })])
    await assert.rejects(remote(cut.url).sys.db.getAllByStream({}, () => {}), errors => /stopped before the end of the rows/.test(errors[0].message))
})

test('what the function of a stream throws ends the call, and the engine stops sending', async () => {
    const many = Array.from({ length: 200 }, (_, index) => JSON.stringify({ rows: [{ id: index }] }))
    const fake = await engine(() => [...many, JSON.stringify({ done: { ok: true, value: null } })])
    const g = remote(fake.url)
    let taken = 0
    await assert.rejects(
        g.sys.db.getAllByStream({}, row => {
            taken += 1
            if (row.id === 2) throw new Error('enough')
        }),
        /enough/,
    )
    assert.equal(taken, 3)
})

test('g.sys has every call of the runner of JavaScript, and nothing else', () => {
    const runner = readFileSync(path.join(RUNNER, 'runner.js'), 'utf8')
    const list = name => [...runner.match(new RegExp(`const ${name} = \\[([\\s\\S]*?)\\];`))[1].matchAll(/'([A-Za-z]+)'/g)].map(match => match[1])
    assert.deepEqual(DB_METHODS, list('DB_METHODS'))
    assert.deepEqual(STREAM_METHODS, list('STREAM_METHODS'))
    assert.deepEqual(SYSTEM_METHODS, list('SYSTEM_METHODS'))
    assert.deepEqual(CACHE_METHODS, list('CACHE_METHODS'))
    const g = remote('http://127.0.0.1:9')
    assert.deepEqual(Object.keys(g.sys).sort(), ['cache', 'db', 'system'])
    assert.deepEqual(Object.keys(g.sys.db).filter(name => name !== 'gen').sort(), [...DB_METHODS, ...STREAM_METHODS].sort())
    assert.deepEqual(Object.keys(g.sys.db.gen).sort(), [...DB_METHODS, ...STREAM_METHODS].map(name => `${name}Gen`).sort())
    assert.deepEqual(Object.keys(g.sys.system).sort(), [...SYSTEM_METHODS].sort())
    assert.deepEqual(Object.keys(g.sys.cache).sort(), [...CACHE_METHODS].sort())
    assert.deepEqual(Object.keys(g.logger).sort(), ['debug', 'error', 'info', 'log', 'warn'])
    assert.ok(Object.isFrozen(g) && Object.isFrozen(g.sys.db) && Object.isFrozen(g.sys.db.gen))
})

test('the types declare the calls g has : the declarations of API Maker, as the code of an account has them', () => {
    const declared = readFileSync(path.join(HERE, '..', 'src', 'types.d.ts'), 'utf8')
    const methodsOf = name => {
        const body = declared.match(new RegExp(`export interface ${name} \\{([\\s\\S]*?)\\n\\}`))[1]
        return [...new Set([...body.matchAll(/^ {4}([A-Za-z]+)(?:<[^(]*>)?\(/gm)].map(match => match[1]))].sort()
    }
    assert.deepEqual(methodsOf('IAMGlobalSysSystem'), [...SYSTEM_METHODS].sort())
    assert.deepEqual(methodsOf('IAMGlobalSysCache'), [...CACHE_METHODS].sort())
    assert.deepEqual(methodsOf('ICommonApisSchema'), [...DB_METHODS, ...STREAM_METHODS].sort())
    assert.deepEqual(methodsOf('ICommonApisGen'), [...DB_METHODS, ...STREAM_METHODS].map(name => `${name}Gen`).sort())
    const source = readFileSync(path.join(ROOT, 'crates', 'am-core', 'assets', 'standalone', 'am-types', 'types.ts'), 'utf8')
    assert.ok(declared.endsWith(source), 'types.d.ts is types.ts of the engine, as it is')
})

test('the enums are the values the runner of JavaScript gives code', () => {
    const require = createRequire(import.meta.url)
    const runner = require(path.join(RUNNER, 'types.js'))
    const names = Object.keys(enums).sort()
    assert.ok(names.length > 30)
    for (const name of names) assert.deepEqual({ ...enums[name] }, { ...runner[name] }, name)
    assert.equal(enums.EEncryptionAlgorithm.AES, 'AES')
})

test('the build for workers and browsers holds no code of Node.js', () => {
    const universal = readFileSync(path.join(HERE, '..', 'src', 'g.js'), 'utf8')
    assert.doesNotMatch(universal, /from 'node:|require\(|import\('\.\/engine/)
    const values = readFileSync(path.join(HERE, '..', 'src', 'values.js'), 'utf8')
    assert.doesNotMatch(values, /from 'node:|require\(/)
    const exported = JSON.parse(readFileSync(path.join(HERE, '..', 'package.json'), 'utf8')).exports
    assert.deepEqual(exported['./g'], { types: './src/g.d.ts', node: './src/g-node.js', default: './src/g.js' })
    assert.deepEqual(exported['./types'], { types: './src/types.d.ts', default: './src/types.js' })
})

/** An app with an api_maker folder. */
function app() {
    const root = folder()
    mkdirSync(path.join(root, 'api_maker'))
    writeFileSync(path.join(root, 'api_maker', 'config.toml'), '[project]\nname = "demo"\n')
    return { root }
}

test('the engine of the api_maker folder runs in this process : without its library, the call says where it looks', async () => {
    const { root } = app()
    const env = { AM_ENGINE_LIBRARY: path.join(root, 'nowhere', 'libam_engine.so'), SUPABASE_URL: undefined, SUPABASE_SECRET_KEY: undefined }
    const g = createG({ cwd: root, env })
    await assert.rejects(g.sys.cache.getKey('k'), errors => errors[0].code === 503 && errors[0].message.includes('nowhere'))
    // A local URL is the folder's too.
    const local = createG({ cwd: root, env: { ...env, SUPABASE_URL: 'http://localhost:54321', SUPABASE_SECRET_KEY: 'sb_secret_env' } })
    await assert.rejects(local.sys.cache.getKey('k'), errors => errors[0].message.includes('AM_ENGINE_LIBRARY'))
})

test('another URL, remote mode and the universal build reach their engine over HTTP, with the secret key', async () => {
    const { root } = app()
    const env = { AM_ENGINE_LIBRARY: path.join(root, 'nowhere', 'libam_engine.so'), SUPABASE_URL: 'http://localhost:54321', SUPABASE_SECRET_KEY: 'sb_secret_env' }
    const elsewhere = await engine(() => ({ ok: true, value: 2 }))
    const far = elsewhere.url.replace('127.0.0.1', 'engine.test')
    const lookups = []
    const fetchVia = (url, init) => {
        lookups.push(url)
        return fetch(url.replace('engine.test', '127.0.0.1'), init)
    }
    assert.equal(await createG({ cwd: root, env: { ...env, SUPABASE_URL: far }, fetch: fetchVia }).sys.cache.getKey('k'), 2)
    assert.equal(lookups[0], `${far}/am/v1/sys/cache.getKey`)
    assert.equal(elsewhere.asked[0].headers.apikey, 'sb_secret_env')
    const remote = createG({ cwd: root, env, engine: 'remote', url: elsewhere.url })
    assert.equal(await remote.sys.cache.getKey('k'), 2)
    assert.deepEqual(await remote.engine(), { api: elsewhere.url, attached: false, inProcess: false })
    await createRemoteG({ env: { ...env, SUPABASE_URL: elsewhere.url } }).sys.cache.getKey('k')
    assert.equal(elsewhere.asked.at(-1).headers.apikey, 'sb_secret_env')
    const legacy = await engine(() => ({ ok: true, value: 3 }))
    await createRemoteG({ env: { SUPABASE_URL: legacy.url, SUPABASE_SERVICE_ROLE_KEY: 'eyJ.role' } }).sys.cache.getKey('k')
    assert.equal(legacy.asked[0].headers.apikey, 'eyJ.role', 'the legacy service_role key')
})

test('API_MAKER=local : the engine of the folder, whatever SUPABASE_URL says ; what the options say is over it', async () => {
    const nowhere = mkdtempSync(path.join(tmpdir(), 'am-g-'))
    try {
        const env = { API_MAKER: 'local', SUPABASE_URL: 'https://api.example.com', SUPABASE_SECRET_KEY: 'k' }
        await assert.rejects(createG({ env, cwd: nowhere }).sys.cache.getKey('k'), errors => /No api_maker folder/.test(errors[0].message))
        const asked = []
        const fetch = async address => { asked.push(String(address)); return new Response('{"ok":true,"value":1}') }
        await createG({ env, cwd: nowhere, engine: 'remote', fetch }).sys.cache.getKey('k')
        assert.match(asked[0], /^https:\/\/api\.example\.com\//)
    } finally {
        rmSync(nowhere, { recursive: true, force: true })
    }
})

test('no engine, no key, or API_MAKER=off : the call says what to do', async () => {
    const empty = folder()
    const none = { SUPABASE_URL: undefined, SUPABASE_SECRET_KEY: undefined, SUPABASE_SERVICE_ROLE_KEY: undefined }
    await assert.rejects(createG({ cwd: empty, env: none }).sys.cache.getKey('k'), errors => /No engine for g/.test(errors[0].message))
    await assert.rejects(createG({ cwd: empty, env: none, engine: 'local' }).sys.cache.getKey('k'), errors => /No api_maker folder/.test(errors[0].message))
    await assert.rejects(createG({ env: none, url: 'https://api.example.com' }).sys.cache.getKey('k'), errors => errors[0].code === 401 && /No secret key/.test(errors[0].message))
    await assert.rejects(createG({ env: { ...none, API_MAKER: 'off' }, url: 'http://127.0.0.1:9', key: 'k' }).sys.cache.getKey('k'), errors => /API_MAKER=off/.test(errors[0].message))
    // A failure to find the engine is not kept : the next call looks again.
    const fake = await engine(() => ({ ok: true, value: 'found' }))
    const options = { cwd: empty, env: none }
    const g = createG(options)
    await assert.rejects(g.sys.cache.getKey('k'))
    options.url = fake.url
    options.key = 'sb_secret_late'
    assert.equal(await g.sys.cache.getKey('k'), 'found')
})

test('the types of g type the calls, the rows of the tables of a Database, the enums (AM_TEST_TYPESCRIPT)', { skip: !process.env.AM_TEST_TYPESCRIPT && 'AM_TEST_TYPESCRIPT names no package of TypeScript' }, async () => {
    const { execFileSync } = await import('node:child_process')
    const compiler = path.join(process.env.AM_TEST_TYPESCRIPT, 'lib', 'tsc.js')
    // test/types/g.check.ts : every line marked @ts-expect-error must be refused, everything else accepted.
    execFileSync(process.execPath, [compiler, '-p', path.join(HERE, 'types', 'tsconfig.json')], { encoding: 'utf8' })
})
