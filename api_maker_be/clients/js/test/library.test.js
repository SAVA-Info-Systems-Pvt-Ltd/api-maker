// The engine of the app's project folder inside the process (src/library.js) : what crosses to the library, where the
// library is found, and, on a real project, supabase-js, Realtime and g through it with no socket opened at all.
//
//     node --test test/library.test.js
//     AM_TEST_LIBRARY_PROJECT=/path/to/api_maker AM_ENGINE_LIBRARY=/path/to/libam_engine.so \
//         AM_ENGINE_ADDON=/path/to/am_engine.node node --test test/library.test.js
//
// The live tests need a project whose migrations made public.notes (id, text, created_at ; readable by anyone ; in the
// publication of Realtime), as crates/am-library/tests/live.rs says.
import assert from 'node:assert/strict'
import { spawn, spawnSync } from 'node:child_process'
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import net from 'node:net'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { createClient } from '../src/index.js'
import { createG } from '../src/g-node.js'
import { LIBRARY_FILE, engineOf, libraryPath, readAnswer, writeHead } from '../src/library.js'
import { ENGINE_PACKAGE } from '../src/names.js'

const HERE = path.dirname(fileURLToPath(import.meta.url))
const PROJECT = process.env.AM_TEST_LIBRARY_PROJECT
const skip = !(PROJECT && process.env.AM_ENGINE_LIBRARY) && 'AM_TEST_LIBRARY_PROJECT and AM_ENGINE_LIBRARY name no project and library'

const noDeno = spawnSync('deno', ['--version']).status !== 0 && 'Deno is not on this machine'

const made = []
after(() => {
    for (const folder of made) rmSync(folder, { recursive: true, force: true })
})

function folder() {
    const made_ = mkdtempSync(path.join(tmpdir(), 'am-library-'))
    made.push(made_)
    return made_
}

test('the head of a request is written as the library reads it, and an answer read as it writes it', () => {
    const head = writeHead('POST', '/rest/v1/notes?select=*', [['apikey', 'k'], ['content-type', 'application/json']])
    // The method, the target, then the count of headers and each one, lengths little-endian.
    assert.equal(head.readUInt32LE(0), 4)
    assert.equal(head.toString('utf8', 4, 8), 'POST')
    assert.equal(head.readUInt32LE(8), 23)
    assert.equal(head.toString('utf8', 12, 35), '/rest/v1/notes?select=*')
    assert.equal(head.readUInt32LE(35), 2)
    assert.equal(head.length, 39 + 4 + 6 + 4 + 1 + 4 + 12 + 4 + 16)
    const accents = writeHead('GET', '/x?é', [])
    assert.equal(accents.readUInt32LE(7), 5, 'lengths are of the bytes of UTF-8')

    const parts = [Buffer.from([201, 0, 0, 0]), Buffer.alloc(4)]
    parts[1].writeUInt32LE(1)
    const name = Buffer.from('content-type')
    const value = Buffer.from('application/json')
    const lengths = Buffer.alloc(8)
    lengths.writeUInt32LE(name.length, 0)
    lengths.writeUInt32LE(value.length, 4)
    const answer = readAnswer(
        Buffer.concat([...parts, lengths.subarray(0, 4), name, lengths.subarray(4), value, Buffer.from('[1]')]),
    )
    assert.deepEqual(answer.headers, [['content-type', 'application/json']])
    assert.equal(answer.status, 201)
    assert.equal(answer.stream, null)
    assert.equal(answer.body.toString(), '[1]')
    const streamed = Buffer.alloc(16)
    streamed.writeUInt16LE(200, 0)
    streamed.writeUInt16LE(1, 2)
    streamed.writeUInt32LE(0, 4)
    streamed.writeBigUInt64LE(42n, 8)
    assert.deepEqual({ ...readAnswer(streamed), body: null }, { status: 200, headers: [], stream: 42, body: null })
})

test('the library is the one AM_ENGINE_LIBRARY names, else the one next to AM_ENGINE_PATH ; its absence says what to install', async () => {
    const root = folder()
    mkdirSync(path.join(root, 'bin'))
    writeFileSync(path.join(root, 'bin', LIBRARY_FILE), '')
    assert.equal(libraryPath({ AM_ENGINE_LIBRARY: path.join(root, 'bin', LIBRARY_FILE) }), path.join(root, 'bin', LIBRARY_FILE))
    assert.equal(libraryPath({ AM_ENGINE_PATH: path.join(root, 'bin', 'api_maker_be') }, root), path.join(root, 'bin', LIBRARY_FILE))
    assert.throws(() => libraryPath({ AM_ENGINE_LIBRARY: path.join(root, 'none') }), /is not there/)
    // From a folder of its own : beside this repository's file npm has installed an engine, which would be found.
    const src = path.join(root, 'src')
    mkdirSync(src)
    writeFileSync(path.join(src, 'package.json'), '{ "type": "module" }')
    for (const file of ['library.js', 'names.js']) copyFileSync(path.join(HERE, '..', 'src', file), path.join(src, file))
    const alone = await import(pathToFileURL(path.join(src, 'library.js')).href)
    assert.throws(
        () => alone.libraryPath({}, root),
        error => error.message.includes(`npm install ${ENGINE_PACKAGE}`) && error.message.includes('AM_ENGINE_LIBRARY'),
    )
})

/** Counts the connections the process opens while `work` runs : the engine of the folder takes none. */
async function connectionsDuring(work) {
    const opened = []
    const connect = net.Socket.prototype.connect
    net.Socket.prototype.connect = function (...args) {
        opened.push(args)
        return connect.apply(this, args)
    }
    const fetch = globalThis.fetch
    globalThis.fetch = () => Promise.reject(new Error('fetch of the network was called'))
    try {
        await work()
    } finally {
        net.Socket.prototype.connect = connect
        globalThis.fetch = fetch
    }
    return opened
}

test('an app which holds this file several times has one engine, and each call gets its own answer', async () => {
    // A bundler makes the copies : one for the middleware of Next.js, one for its pages.
    const second = await import('../src/library.js?second')
    assert.notEqual(second.engineOf, engineOf)
    const kept = globalThis[Symbol.for('apimaker.dev/client/engines')]
    const before = { addon: kept.addon, keeper: kept.keeper }
    const opened = []
    // An addon which answers later, the last question first : a body which says what was asked.
    const waiting = []
    kept.keeper = setInterval(() => {}, 0x7fffffff)
    kept.addon = {
        open: options => opened.push(JSON.parse(options).project),
        close: () => {},
        fetch: (_engine, head, _body, id) => {
            const length = head.readUInt32LE(4 + head.readUInt32LE(0))
            const start = 8 + head.readUInt32LE(0)
            waiting.push({ id, body: head.subarray(start, start + length) })
            return true
        },
    }
    try {
        const [ours, theirs] = [engineOf('/nowhere/api_maker'), second.engineOf('/nowhere/api_maker')]
        assert.equal(theirs, ours)
        assert.deepEqual(opened, ['/nowhere/api_maker'])
        const asked = Array.from({ length: 20 }, (_, at) => `/rest/v1/notes?id=eq.${at}`)
        const answers = asked.map((target, at) => (at % 2 ? ours : theirs).fetch(`http://localhost${target}`).then(answer => answer.text()))
        await new Promise(resolve => setImmediate(resolve))
        for (const { id, body } of waiting.reverse()) {
            const settle = kept.pending.get(id)
            kept.pending.delete(id)
            settle(Buffer.concat([Buffer.from([200, 0, 0, 0, 0, 0, 0, 0]), body]))
        }
        assert.deepEqual(await Promise.all(answers), asked)
        ours.close()
    } finally {
        clearInterval(kept.keeper)
        Object.assign(kept, before)
    }
})

test('every thread of the app, and every copy of this file in it, gets the answers to its own questions', { skip }, async () => {
    const asks = `
        import { workerData } from 'node:worker_threads'
        const { name, file } = workerData
        const { engineOf } = await import(file)
        const engine = engineOf(${JSON.stringify(PROJECT)})
        const { keys } = await engine.describe()
        const wrong = []
        await Promise.all(Array.from({ length: 200 }, async (_, at) => {
            // A table which is not there : the engine says its name.
            const table = \`none_of_\${name}_\${at}\`
            const said = await (await engine.fetch(\`http://localhost/rest/v1/\${table}\`, { headers: { apikey: keys.publishable } })).text()
            if (!said.includes(\`public.\${table}'\`)) wrong.push(\`\${table} : \${said.slice(0, 200)}\`)
        }))
        if (wrong.length) throw new Error(\`\${name} : \${wrong.length} answers of somebody else, as \${wrong[0]}\`)
    `
    const { Worker } = await import('node:worker_threads')
    const file = new URL('../src/library.js', import.meta.url).href
    const thread = (name, address) =>
        new Promise((resolve, reject) => {
            const worker = new Worker(new URL(`data:text/javascript,${encodeURIComponent(asks)}`), { workerData: { name, file: address } })
            worker.once('error', reject)
            worker.once('exit', code => (code === 0 ? resolve() : reject(new Error(`${name} ended with ${code}`))))
        })
    await Promise.all([thread('one', file), thread('two', file), thread('three', `${file}?copy`)])
})

test('supabase-js, Realtime and g reach the engine of the folder in this process, and no socket is opened', { skip, timeout: 300000 }, async () => {
    const folder_ = path.resolve(PROJECT)
    const engine = engineOf(folder_)
    assert.equal(engineOf(folder_), engine, 'one engine for a folder')
    assert.throws(() => engineOf(folder_, { listen: true }), /the same way/)
    assert.equal(await engine.ready(), true)
    const { keys } = await engine.describe()
    const opened = await connectionsDuring(async () => {
        const supabase = createClient('http://127.0.0.1:54321', keys.service_role, { apiMaker: { project: folder_ } })
        const text = `from the test ${process.pid} ${Date.now()}`
        const inserted = await supabase.from('notes').insert({ text }).select()
        assert.equal(inserted.status, 201, JSON.stringify(inserted.error))
        assert.equal(inserted.statusText, 'Created')
        assert.equal(inserted.data[0].text, text)
        const id = inserted.data[0].id
        const counted = await supabase.from('notes').select('id', { count: 'exact', head: true })
        assert.equal(counted.status, 200)
        assert.ok(counted.count >= 1)
        const changed = await supabase.from('notes').update({ text: `${text} (changed)` }).eq('id', id).select()
        assert.equal(changed.data[0].text, `${text} (changed)`)
        const anon = createClient('http://127.0.0.1:54321', keys.anon, { apiMaker: { project: folder_ } })
        const read = await anon.from('notes').select('text').eq('id', id).single()
        assert.equal(read.data.text, `${text} (changed)`)
        const refused = await createClient('http://127.0.0.1:54321', 'not-a-key', { apiMaker: { project: folder_ } }).from('notes').select()
        assert.equal(refused.status, 401)
        assert.equal(refused.statusText, 'Unauthorized')

        // Storage : a bucket, a file up and down.
        const bucket = `am-library-${process.pid}`
        const made_ = await supabase.storage.createBucket(bucket, { public: false })
        assert.equal(made_.error, null, JSON.stringify(made_.error))
        const uploaded = await supabase.storage.from(bucket).upload('hello.txt', new Blob(['hello, engine']), { contentType: 'text/plain' })
        assert.equal(uploaded.error, null, JSON.stringify(uploaded.error))
        const downloaded = await supabase.storage.from(bucket).download('hello.txt')
        assert.equal(await downloaded.data.text(), 'hello, engine')
        await supabase.storage.from(bucket).remove(['hello.txt'])
        await supabase.storage.deleteBucket(bucket)

        // Auth : a user made by the service role, then signed in with its password.
        const email = `library-${process.pid}-${Date.now()}@example.com`
        const user = await supabase.auth.admin.createUser({ email, password: 'a strong password 1', email_confirm: true })
        assert.equal(user.error, null, JSON.stringify(user.error))
        const signing = createClient('http://127.0.0.1:54321', keys.anon, { apiMaker: { project: folder_ }, auth: { persistSession: false } })
        const signed = await signing.auth.signInWithPassword({ email, password: 'a strong password 1' })
        assert.equal(signed.error, null, JSON.stringify(signed.error))
        assert.equal(signed.data.user.email, email)
        await supabase.auth.admin.deleteUser(user.data.user.id)

        // Realtime : a change of the table reaches the channel, through the socket of the engine.
        const channel = supabase.channel(`notes-${process.pid}`)
        const heard = new Promise(resolve =>
            channel.on('postgres_changes', { event: 'INSERT', schema: 'public', table: 'notes' }, payload => resolve(payload)),
        )
        await new Promise((resolve, reject) =>
            channel.subscribe((status, error) => (status === 'SUBSCRIBED' ? resolve() : error && reject(error))),
        )
        let payload = null
        for (let tries = 0; tries < 40 && !payload; tries++) {
            await supabase.from('notes').insert({ text: `realtime ${tries}` })
            payload = await Promise.race([heard, new Promise(resolve => setTimeout(resolve, 500, null))])
        }
        assert.ok(payload, 'the change reached the channel')
        assert.ok(payload.new.text.startsWith('realtime '))
        await supabase.removeAllChannels()

        // g : the same engine, its calls made by the library.
        const g = createG({ project: folder_, engine: 'local' })
        const notes = { instance: 'supabase', database: 'postgres', collection: 'public.notes' }
        const rows = await g.sys.db.gen.getAllGen(notes)
        assert.ok(rows.some(row => row.id === id))
        assert.ok(rows[0].created_at instanceof Date, 'a date of a row is a Date')
        let streamed = 0
        await g.sys.db.gen.getAllByStreamGen(notes, async () => {
            streamed++
        })
        assert.equal(streamed, rows.length)
        await assert.rejects(g.sys.db.gen.getAllGen({ ...notes, collection: 'public.no_such_table' }), errors => Array.isArray(errors) && errors.length > 0)
        assert.deepEqual(await g.engine(), { api: null, attached: true, inProcess: true })

        // A request aborted while it is answered rejects as fetch rejects.
        const stop = new AbortController()
        const aborted = engine.fetch('http://127.0.0.1:54321/rest/v1/notes', { headers: { apikey: keys.service_role }, signal: stop.signal })
        stop.abort()
        await assert.rejects(aborted, error => error.name === 'AbortError')
        await supabase.from('notes').delete().eq('id', id)
    })
    assert.deepEqual(opened, [], 'no socket was opened : nothing went over the network')
})

test('an app whose work is done ends, its engine with it', { skip, timeout: 300000 }, () => {
    const script = `
        import { createClient } from ${JSON.stringify(path.join(HERE, '..', 'src', 'index.js'))}
        import { engineOf } from ${JSON.stringify(path.join(HERE, '..', 'src', 'library.js'))}
        const folder = ${JSON.stringify(path.resolve(PROJECT))}
        const { keys } = await engineOf(folder).describe()
        const supabase = createClient('http://127.0.0.1:54321', keys.service_role, { apiMaker: { project: folder } })
        const { status } = await supabase.from('notes').select('id').limit(1)
        console.log('answered', status)
    `
    const began = Date.now()
    const ran = spawnSync(process.execPath, ['--input-type=module', '-e', script], { encoding: 'utf8', timeout: 120000, env: process.env })
    assert.equal(ran.status, 0, ran.stderr)
    assert.match(ran.stdout, /answered 200/)
    assert.ok(Date.now() - began < 60000, 'it ended by itself')
})

test('an app on Deno has the engine in its process too, with three permissions', { skip: skip || noDeno, timeout: 300000 }, () => {
    const script = `
        import { createG } from './src/g-node.js'
        import { createClient } from './src/index.js'
        import { engineOf } from './src/library.js'
        const project = ${JSON.stringify(path.resolve(PROJECT))}
        const { keys } = await engineOf(project).describe()
        const supabase = createClient('http://127.0.0.1:54321', keys.service_role, { apiMaker: { project } })
        const { status } = await supabase.from('notes').select('id').limit(1)
        const g = createG({ project, engine: 'local' })
        const rows = await g.sys.db.gen.getAllGen({ instance: 'supabase', database: 'postgres', collection: 'public.notes' })
        console.log('answered', status, Array.isArray(rows), 'on Deno', Deno.version.deno)
    `
    const permissions = ['--no-prompt', '--allow-ffi', '--allow-read', '--allow-env']
    // The script comes on its standard input : its imports are read from the folder it runs in, the one of the client.
    const ran = spawnSync('deno', ['run', ...permissions, '-'], { input: script, cwd: path.join(HERE, '..'), encoding: 'utf8', timeout: 120000, env: process.env })
    assert.equal(ran.status, 0, ran.stderr)
    assert.match(ran.stdout, /answered 200 true on Deno 2\./)
})

test('an app ended by a signal it does not listen to closes its engine first', { skip, timeout: 300000 }, async () => {
    const script = `
        import { engineOf } from ${JSON.stringify(path.join(HERE, '..', 'src', 'library.js'))}
        const engine = engineOf(${JSON.stringify(path.resolve(PROJECT))}, { log: 'stderr' })
        await engine.ready()
        console.log('ready')
        setInterval(() => {}, 1000)
    `
    const child = spawn(process.execPath, ['--input-type=module', '-e', script], { env: process.env })
    let said = ''
    child.stderr.on('data', data => (said += data))
    await new Promise((resolve, reject) => {
        child.stdout.on('data', data => String(data).includes('ready') && resolve())
        child.once('exit', code => reject(new Error(`ended before it was ready (${code}) : ${said}`)))
    })
    const ended = new Promise(resolve => child.once('exit', (code, signal) => resolve({ code, signal })))
    child.kill('SIGTERM')
    const { signal } = await ended
    assert.equal(signal, 'SIGTERM', 'the signal does what it does')
    assert.match(said, /Server stopped/, 'the engine stopped before the process ended')
})
