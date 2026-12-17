// Tests of the client : it is supabase-js (the same exports), API_MAKER=off and remote mode start nothing, the engine
// of a folder runs in the process (its library is found or named : test/library.test.js runs it), the browser build
// holds no Node.js code.
//     node --test test/
import assert from 'node:assert/strict'
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'
import { fileURLToPath } from 'node:url'
import * as supabase from '@supabase/supabase-js'
import * as browser from '../src/browser.js'
import * as client from '../src/index.js'
import { attach, engineCommand, projectFolder, verbArguments } from '../src/engine.js'
import { CLIENT_PACKAGE, ENGINE_PACKAGE } from '../src/names.js'

const HERE = path.dirname(fileURLToPath(import.meta.url))
const made = []
after(() => {
    for (const folder of made) rmSync(folder, { recursive: true, force: true })
})

function folder() {
    const made_ = mkdtempSync(path.join(tmpdir(), 'am-client-'))
    made.push(made_)
    return made_
}

/** An app with an api_maker folder, and a fake engine which says how it was called and describes an engine. */
function app() {
    const root = folder()
    mkdirSync(path.join(root, 'api_maker'))
    writeFileSync(path.join(root, 'api_maker', 'config.toml'), '[project]\nname = "demo"\n')
    const program = path.join(root, 'api_maker_be')
    writeFileSync(
        program,
        `#!/bin/sh\necho "$*" > "${root}/called"\necho '{"pid": 7, "api": "http://127.0.0.1:54999", "panel": "http://127.0.0.1:54998", "keys": {}}'\n`,
    )
    chmodSync(program, 0o755)
    return { root, program, called: () => readFileSync(path.join(root, 'called'), 'utf8').trim() }
}

test('the client exports what supabase-js exports', () => {
    assert.deepEqual(Object.keys(client).sort(), Object.keys(supabase).sort())
    assert.deepEqual(Object.keys(browser).sort(), Object.keys(supabase).sort())
    assert.equal(client.SupabaseClient, supabase.SupabaseClient)
    assert.notEqual(client.createClient, supabase.createClient)
})

test('API_MAKER=off and remote mode give plain supabase-js, and start nothing', () => {
    const { root } = app()
    const before = process.env.API_MAKER
    process.env.API_MAKER = 'off'
    try {
        const made_ = client.createClient('http://127.0.0.1:54321', 'key', { apiMaker: { project: path.join(root, 'api_maker') } })
        assert.ok(made_ instanceof supabase.SupabaseClient)
        assert.equal(made_.supabaseUrl, 'http://127.0.0.1:54321')
    } finally {
        if (before === undefined) delete process.env.API_MAKER
        else process.env.API_MAKER = before
    }
    const remote = client.createClient('https://api.example.com', 'key', { apiMaker: { engine: 'remote' } })
    assert.equal(remote.supabaseUrl, 'https://api.example.com')
    // auto : a URL of another machine is that machine's.
    const elsewhere = client.createClient('https://api.example.com', 'key', { apiMaker: { project: path.join(root, 'api_maker') } })
    assert.equal(elsewhere.supabaseUrl, 'https://api.example.com')
})

test('a local URL runs the engine of the folder in this process : without its library, it says where it looks', () => {
    const { root } = app()
    const before = process.env.AM_ENGINE_LIBRARY
    process.env.AM_ENGINE_LIBRARY = path.join(root, 'nowhere', 'libam_engine.so')
    try {
        assert.throws(
            () => client.createClient('http://127.0.0.1:54321', 'key', { apiMaker: { project: path.join(root, 'api_maker') } }),
            error => error.message.includes('AM_ENGINE_LIBRARY names') && error.message.includes('nowhere'),
        )
        // Nothing of it is started for a URL of another machine, nor in remote mode.
        assert.ok(client.createClient('https://api.example.com', 'key', { apiMaker: { project: path.join(root, 'api_maker') } }))
        assert.ok(client.createClient('http://127.0.0.1:54321', 'key', { apiMaker: { engine: 'remote', project: path.join(root, 'api_maker') } }))
    } finally {
        if (before === undefined) delete process.env.AM_ENGINE_LIBRARY
        else process.env.AM_ENGINE_LIBRARY = before
    }
})

test('attach finds the engine program of a folder (or starts it), for an app which wants it as a process of its own', () => {
    const { root, program, called } = app()
    const before = process.env.AM_ENGINE_PATH
    process.env.AM_ENGINE_PATH = program
    try {
        assert.equal(attach(path.join(root, 'api_maker')).pid, 7)
        assert.equal(called(), `project attach --json --dir=${path.join(root, 'api_maker')}`)
    } finally {
        if (before === undefined) delete process.env.AM_ENGINE_PATH
        else process.env.AM_ENGINE_PATH = before
    }
})

test('the folder of the project is ./api_maker when it holds config.toml', () => {
    const { root } = app()
    assert.equal(projectFolder(undefined, root), path.join(root, 'api_maker'))
    assert.equal(projectFolder(undefined, folder()), null)
    assert.deepEqual(verbArguments('attach', ['--json'], { AM_ENGINE_PATH: '/x' }), ['project', 'attach', '--json'])
    assert.deepEqual(verbArguments('attach', ['--json'], {}), ['attach', '--json'])
})

test('without AM_ENGINE_PATH the commands go to the launcher of the engine package, and its absence is said', () => {
    const own = JSON.parse(readFileSync(path.join(HERE, '..', 'package.json'), 'utf8'))
    const [engine] = Object.keys(own.optionalDependencies ?? {})
    assert.ok(engine, 'the client names the engine package it starts')
    // The names of clients/names.json, as clients/names.py wrote them : the package and the code say the same ones.
    assert.equal(ENGINE_PACKAGE, engine)
    assert.equal(CLIENT_PACKAGE, own.name)
    assert.deepEqual(engineCommand({ AM_ENGINE_PATH: '/opt/am/api_maker_be' }), { command: '/opt/am/api_maker_be', prefix: [] })
    let found
    try {
        found = engineCommand({})
    } catch (error) {
        // The package of this machine is not installed : the person is told how to add it, or how to do without it.
        assert.ok(error.message.includes(`npm install ${engine} `), error.message)
        assert.ok(error.message.includes('AM_ENGINE_PATH'), error.message)
        return
    }
    assert.equal(found.command, process.execPath)
    assert.ok(found.prefix[0].endsWith(path.join(...engine.split('/'), 'bin', 'api-maker.js')), found.prefix[0])
})

test('the browser build holds no Node.js code', () => {
    const text = readFileSync(path.join(HERE, '..', 'src', 'browser.js'), 'utf8')
    assert.doesNotMatch(text, /node:|child_process|require\(/)
    assert.doesNotMatch(text, /from '\.\/engine\.js'/)
})

test('api-maker passes project verbs to the program AM_ENGINE_PATH names', async () => {
    const { program, called } = app()
    const { spawnSync } = await import('node:child_process')
    const ran = spawnSync(process.execPath, [path.join(HERE, '..', 'bin', 'api-maker.js'), 'supabase', 'status', '-o', 'env'], {
        encoding: 'utf8',
        env: { ...process.env, AM_ENGINE_PATH: program },
    })
    assert.equal(ran.status, 0, ran.stderr)
    assert.equal(called(), 'project supabase status -o env')
})

test('api-maker hook new is a project verb too', async () => {
    const { program, called } = app()
    const { spawnSync } = await import('node:child_process')
    const ran = spawnSync(process.execPath, [path.join(HERE, '..', 'bin', 'api-maker.js'), 'hook', 'new', 'send-email', '--provider=smtp'], {
        encoding: 'utf8',
        env: { ...process.env, AM_ENGINE_PATH: program },
    })
    assert.equal(ran.status, 0, ran.stderr)
    assert.equal(called(), 'project hook new send-email --provider=smtp')
})
