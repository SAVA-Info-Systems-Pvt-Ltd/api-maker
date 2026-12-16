#!/usr/bin/env node
// `api-maker` of the client package : the commands of the engine (npx api-maker supabase status -o env…), passed to
// the engine package's launcher, or to the program AM_ENGINE_PATH names.
import { spawn } from 'node:child_process'
import { engineCommand } from '../src/engine.js'

const PROJECT_VERBS = ['project', 'supabase', 'dev', 'stop', 'status', 'attach', 'doctor', 'logs', 'hook', 'hooks']
const args = process.argv.slice(2)
let command
let prefix
try {
    ;({ command, prefix } = engineCommand())
} catch (error) {
    process.stderr.write(`❌  ${error.message}\n`)
    process.exit(2)
}
// The program itself takes project verbs as `project <verb>` ; the launcher maps them.
const passed = process.env.AM_ENGINE_PATH && PROJECT_VERBS.includes(args[0]) ? (args[0] === 'project' ? args : ['project', ...args]) : args
const child = spawn(command, [...prefix, ...passed], { stdio: 'inherit' })
for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) {
    process.on(signal, () => {
        if (process.platform !== 'win32' && child.exitCode === null) child.kill(signal)
    })
}
child.on('error', (error) => {
    process.stderr.write(`❌  ${command} could not be started : ${error.message}\n`)
    process.exit(2)
})
child.on('exit', (code) => process.exit(code ?? 1))
