// Runs tests which are written for Deno (`Deno.test`, the asserts of its standard library) in Node : the ones supabase-js has for Edge
// Functions. Prints a list of what passed and what did not, as JSON.
//   node deno_in_node.mjs <file.test.ts> …
import { registerHooks } from 'node:module'
import { isAbsolute, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'

const asserts = `data:text/javascript,${encodeURIComponent(`
import * as assert from 'node:assert/strict'
export const assertEquals = (a, b, why) => assert.deepStrictEqual(a, b, why)
export const assertExists = (a, why) => { if (a === null || a === undefined) assert.fail(why ?? 'it is not there') }
export const assert_ = assert
`)}`
const files = process.argv.slice(2).map((file) => (isAbsolute(file) ? file : resolve(file)))
const built = (name) => pathToFileURL(resolve(files[0], '../../../dist', name)).href
registerHooks({
  resolve(name, context, next) {
    if (/^https:\/\/deno\.land\/std@[^/]+\/assert\//.test(name)) return { url: asserts, format: 'module', shortCircuit: true }
    if (name === '@supabase/supabase-js') return { url: built('index.mjs'), format: 'module', shortCircuit: true }
    if (name === '@supabase/supabase-js/cors') return { url: built('cors.mjs'), format: 'module', shortCircuit: true }
    return next(name, context)
  },
})
const tests = [], results = []
globalThis.Deno = {
  env: { get: (name) => process.env[name] },
  test: (name, ...rest) => { const all = typeof name === 'string' ? { name } : typeof name === 'function' ? { name: name.name, fn: name } : name; tests.push({ ...all, fn: all.fn ?? rest.at(-1) }) },
}
/** One test, and its steps as tests of their own. */
async function tell(name, test) {
  let ran = true
  const steps = { name, step: (step, run) => { const [title, fn] = typeof step === 'string' ? [step, run] : typeof step === 'function' ? [step.name, step] : [step.name, step.fn]; return tell(`${name} : ${title}`, fn) } }
  try { await test(steps) } catch (error) { ran = false; results.push({ name, passed: false, why: String(error?.stack ?? error).slice(0, 1500) }) }
  if (ran) results.push({ name, passed: true })
  return ran
}
for (const file of files) {
  await import(pathToFileURL(file).href)
  for (const test of tests.splice(0)) if (!test.ignore) await tell(test.name, test.fn)
}
console.log(JSON.stringify(results))
process.exit(results.every((test) => test.passed) ? 0 : 1)
