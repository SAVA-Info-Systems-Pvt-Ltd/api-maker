#!/usr/bin/env node
// The company directory of the suite : an OpenID Connect issuer whose tokens the project takes
// ([auth.third_party.custom.directory] of supabase/config.jsonc), as a real project takes the tokens of Firebase, Auth0,
// Cognito, Clerk or WorkOS. Supabase reads its keys when it starts, so it must answer before (npm run supabase:start
// starts it first) ; API Maker reads them at its start too, and again for a key it does not know yet.
//   node scripts/issuer.mjs start    in the background, unless it answers already
//   node scripts/issuer.mjs stop
//   node scripts/issuer.mjs serve    in this process
// Its key is made once and kept in .issuer/key.json (not committed) : the suite signs the directory's tokens with it
// (tests/support/issuer.ts).
import { spawn } from 'node:child_process'
import { createPublicKey, generateKeyPairSync } from 'node:crypto'
import { existsSync, mkdirSync, openSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import http from 'node:http'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import ts from 'typescript'

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const FOLDER = path.join(ROOT, '.issuer')
const KEY = path.join(FOLDER, 'key.json')
const PID = path.join(FOLDER, 'pid')

/** The issuer the settings name : `issuer_url` of auth.third_party.custom.directory. */
function issuerUrl() {
    const file = path.join(ROOT, 'supabase', 'config.jsonc')
    const read = ts.parseConfigFileTextToJson(file, readFileSync(file, 'utf8'))
    if (read.error) throw new Error(`supabase/config.jsonc : ${ts.flattenDiagnosticMessageText(read.error.messageText, '\n')}`)
    const url = read.config?.auth?.third_party?.custom?.directory?.issuer_url
    if (typeof url !== 'string' || !url) throw new Error('supabase/config.jsonc has no auth.third_party.custom.directory.issuer_url')
    return url.replace(/\/+$/, '')
}

/** The key of the directory : made the first time, then kept. */
function directoryKey() {
    if (!existsSync(KEY)) {
        mkdirSync(FOLDER, { recursive: true })
        const { privateKey } = generateKeyPairSync('rsa', { modulusLength: 2048 })
        // The same key id everywhere : Auth names it in a refusal the suite records.
        const kept = { kid: 'directory-1', jwk: privateKey.export({ format: 'jwk' }) }
        writeFileSync(KEY, `${JSON.stringify(kept, null, 2)}\n`, { mode: 0o600 })
    }
    return JSON.parse(readFileSync(KEY, 'utf8'))
}

/** Whether the directory answers at its address, as itself. */
async function answers(issuer) {
    try {
        const answer = await fetch(`${issuer}/.well-known/openid-configuration`, { signal: AbortSignal.timeout(1000) })
        return answer.ok && (await answer.json()).issuer === issuer
    } catch {
        return false
    }
}

function serve() {
    const issuer = issuerUrl()
    const { kid, jwk } = directoryKey()
    const published = { ...createPublicKey({ key: jwk, format: 'jwk' }).export({ format: 'jwk' }), kid, alg: 'RS256', use: 'sig' }
    const address = new URL(issuer)
    const base = address.pathname.replace(/\/+$/, '')
    const discovery = {
        issuer,
        jwks_uri: `${issuer}/jwks`,
        response_types_supported: ['id_token'],
        subject_types_supported: ['public'],
        id_token_signing_alg_values_supported: ['RS256'],
    }
    http.createServer((request, response) => {
        const send = (status, body) => {
            response.writeHead(status, { 'content-type': 'application/json' })
            response.end(JSON.stringify(body))
        }
        const asked = (request.url ?? '').split('?')[0]
        if (asked === `${base}/.well-known/openid-configuration`) return send(200, discovery)
        if (asked === `${base}/jwks`) return send(200, { keys: [published] })
        return send(404, { error: 'not_found' })
    }).listen(Number(address.port || 80), address.hostname, () => console.log(`The directory answers at ${issuer}`))
}

async function start() {
    const issuer = issuerUrl()
    directoryKey()
    if (await answers(issuer)) {
        console.log(`The directory answers already at ${issuer}.`)
        return
    }
    const log = openSync(path.join(FOLDER, 'issuer.log'), 'a')
    const child = spawn(process.execPath, [fileURLToPath(import.meta.url), 'serve'], {
        detached: true,
        stdio: ['ignore', log, log],
        windowsHide: true,
    })
    child.unref()
    writeFileSync(PID, `${child.pid}\n`)
    for (let tries = 0; tries < 50; tries++) {
        if (await answers(issuer)) {
            console.log(`The directory answers at ${issuer} (process ${child.pid}).`)
            return
        }
        await new Promise((done) => setTimeout(done, 200))
    }
    console.error(`The directory does not answer at ${issuer} : see .issuer/issuer.log.`)
    process.exit(1)
}

function stop() {
    if (!existsSync(PID)) return
    try {
        process.kill(Number(readFileSync(PID, 'utf8')))
        console.log('The directory stopped.')
    } catch {
        // Gone already.
    }
    rmSync(PID, { force: true })
}

const command = process.argv[2]
if (command === 'serve') serve()
else if (command === 'start') await start()
else if (command === 'stop') stop()
else {
    console.error('Usage : node scripts/issuer.mjs start|stop|serve')
    process.exit(2)
}
