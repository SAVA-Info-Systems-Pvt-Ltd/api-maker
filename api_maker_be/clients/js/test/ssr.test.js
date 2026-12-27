// `/ssr` : @supabase/ssr with the engine of the project attached (src/ssr.js), and in a browser @supabase/ssr itself. On a real
// project : a session which is kept in cookies, through the engine in this process, with no request over the network.
//
//     node --test test/ssr.test.js
//     AM_TEST_LIBRARY_PROJECT=/path/to/api_maker AM_ENGINE_LIBRARY=/path/to/libam_engine.so \
//         AM_ENGINE_ADDON=/path/to/am_engine.node node --test test/ssr.test.js
//
// The live test needs a project which allows sign-ups without a confirmation, or anonymous sign-ins.
import assert from 'node:assert/strict'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'
import { fileURLToPath } from 'node:url'
import * as supabase from '@supabase/ssr'
import * as ssr from '../src/ssr.js'
import * as browser from '../src/ssr-browser.js'

const HERE = path.dirname(fileURLToPath(import.meta.url))
const PROJECT = process.env.AM_TEST_LIBRARY_PROJECT
const skip = !(PROJECT && process.env.AM_ENGINE_LIBRARY) && 'AM_TEST_LIBRARY_PROJECT and AM_ENGINE_LIBRARY name no project and library'

const root = mkdtempSync(path.join(tmpdir(), 'am-ssr-'))
mkdirSync(path.join(root, 'api_maker'))
writeFileSync(path.join(root, 'api_maker', 'config.toml'), '[project]\nname = "demo"\n')
after(() => rmSync(root, { recursive: true, force: true }))
const project = path.join(root, 'api_maker')

/** (@supabase/ssr is CommonJS in Node.js : its SupabaseClient is of the other build of supabase-js.) */
const isClient = made => made.constructor.name === 'SupabaseClient' && typeof made.auth.getUser === 'function'

/** The cookies of one browser, as Next.js gives them to createServerClient. */
function cookies() {
    const jar = new Map()
    return {
        jar,
        getAll: () => [...jar].map(([name, value]) => ({ name, value })),
        setAll: all => all.forEach(({ name, value }) => (value ? jar.set(name, value) : jar.delete(name))),
    }
}

test('it exports what @supabase/ssr exports, on a server and in a browser', () => {
    const names = Object.keys(supabase).filter(name => name !== 'default' && name !== '__esModule').sort()
    for (const build of [ssr, browser]) {
        assert.deepEqual(Object.keys(build).filter(name => name !== 'default' && name !== '__esModule').sort(), names)
        assert.notEqual(build.createServerClient, supabase.createServerClient)
        assert.equal(build.parseCookieHeader, supabase.parseCookieHeader)
    }
})

test('the client is the one of @supabase/ssr : a session comes from the cookies, the apiMaker block goes no further', async () => {
    const before = process.env.API_MAKER
    process.env.API_MAKER = 'off'
    try {
        for (const build of [ssr, browser]) {
            const asked = []
            const { jar, ...methods } = cookies()
            const encoded = text => Buffer.from(JSON.stringify(text)).toString('base64url')
            const token = `${encoded({ alg: 'HS256', typ: 'JWT' })}.${encoded({ sub: 'u1', exp: Math.floor(Date.now() / 1000) + 3600 })}.c2ln`
            jar.set('sb-127-auth-token', `base64-${encoded({ access_token: token, refresh_token: 'r', token_type: 'bearer', expires_in: 3600, expires_at: Math.floor(Date.now() / 1000) + 3600, user: { id: 'u1' } })}`)
            const client = build.createServerClient('http://127.0.0.1:54321', 'key', {
                cookies: methods,
                apiMaker: { project },
                global: {
                    fetch: async (address, init) => {
                        asked.push([String(address), new Headers(init.headers).get('authorization')])
                        return new Response('[]', { headers: { 'content-type': 'application/json' } })
                    },
                },
            })
            assert.ok(isClient(client))
            await client.from('notes').select()
            assert.deepEqual(asked, [['http://127.0.0.1:54321/rest/v1/notes?select=*', `Bearer ${token}`]])
            assert.ok(isClient(build.createBrowserClient('http://127.0.0.1:54321', 'key', { apiMaker: { project } })))
        }
    } finally {
        if (before === undefined) delete process.env.API_MAKER
        else process.env.API_MAKER = before
    }
})

test('a local URL runs the engine of the folder, another machine is reached by its URL', () => {
    const before = process.env.AM_ENGINE_LIBRARY
    process.env.AM_ENGINE_LIBRARY = path.join(root, 'nowhere', 'libam_engine.so')
    try {
        const { jar: _jar, ...methods } = cookies()
        for (const create of [ssr.createServerClient, ssr.createBrowserClient]) {
            assert.throws(() => create('http://127.0.0.1:54321', 'key', { cookies: methods, apiMaker: { project } }), /AM_ENGINE_LIBRARY names/)
            assert.ok(create('https://api.example.com', 'key', { cookies: methods, apiMaker: { project } }))
            assert.ok(create('http://127.0.0.1:54321', 'key', { cookies: methods, apiMaker: { engine: 'remote', project } }))
        }
    } finally {
        if (before === undefined) delete process.env.AM_ENGINE_LIBRARY
        else process.env.AM_ENGINE_LIBRARY = before
    }
})

test('API_MAKER=local : the server of an app with a public URL has the engine of its folder', () => {
    const before = { library: process.env.AM_ENGINE_LIBRARY, mode: process.env.API_MAKER }
    process.env.AM_ENGINE_LIBRARY = path.join(root, 'nowhere', 'libam_engine.so')
    process.env.API_MAKER = 'local'
    try {
        const { jar: _jar, ...methods } = cookies()
        const create = apiMaker => ssr.createServerClient('https://api.example.com', 'key', { cookies: methods, apiMaker: { project, ...apiMaker } })
        assert.throws(() => create(), /AM_ENGINE_LIBRARY names/)
        // What the code says is over it, a folder which is no project too.
        for (const said of [{ engine: 'auto' }, { engine: 'remote' }, { engine: 'off' }, { project: root }]) assert.ok(isClient(create(said)))
        for (const other of ['remote', 'off', 'something', '']) {
            process.env.API_MAKER = other
            assert.ok(isClient(create()), other)
        }
    } finally {
        for (const [name, value] of [['AM_ENGINE_LIBRARY', before.library], ['API_MAKER', before.mode]]) {
            if (value === undefined) delete process.env[name]
            else process.env[name] = value
        }
    }
})

test('the browser build holds no Node.js code', () => {
    const text = readFileSync(path.join(HERE, '..', 'src', 'ssr-browser.js'), 'utf8')
    assert.doesNotMatch(text, /node:|child_process|require\(/)
    assert.doesNotMatch(text, /from '\.\/(attach|engine|library)\.js'/)
})

test('the types are the ones of @supabase/ssr, with the apiMaker options (AM_TEST_TYPESCRIPT)', { skip: !process.env.AM_TEST_TYPESCRIPT && 'AM_TEST_TYPESCRIPT names no package of TypeScript' }, async () => {
    const { execFileSync } = await import('node:child_process')
    // test/types/ssr.check.ts : every line marked @ts-expect-error must be refused, everything else accepted.
    execFileSync(process.execPath, [path.join(process.env.AM_TEST_TYPESCRIPT, 'lib', 'tsc.js'), '-p', path.join(HERE, 'types', 'tsconfig.ssr.json')], { encoding: 'utf8' })
})

test('on a project : a session in cookies, read again by the next request, and no network', { skip }, async () => {
    const { engineOf } = await import('../src/library.js')
    const { keys } = await engineOf(PROJECT).describe()
    const network = globalThis.fetch
    globalThis.fetch = async address => assert.fail(`${address} was asked over the network`)
    try {
        const { jar, ...methods } = cookies()
        const request = () => ssr.createServerClient('http://127.0.0.1:54321', keys.publishable, { cookies: methods, apiMaker: { project: PROJECT } })
        const signedIn = await request().auth.signUp({ email: `ssr-${Date.now()}@example.com`, password: 'A-long-Passw0rd' })
        assert.equal(signedIn.error, null)
        assert.ok(signedIn.data.session, 'the project confirms every address : no session')
        await new Promise(resolve => setTimeout(resolve, 50))
        assert.ok([...jar.keys()].some(name => /^sb-.*-auth-token/.test(name)), 'the session is in the cookies')
        // The next request of the same browser : another client, the same cookies.
        const { data, error } = await request().auth.getUser()
        assert.equal(error, null)
        assert.equal(data.user.id, signedIn.data.user.id)
    } finally {
        globalThis.fetch = network
    }
})
