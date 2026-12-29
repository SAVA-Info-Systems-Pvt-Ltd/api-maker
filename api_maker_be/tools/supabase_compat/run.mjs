#!/usr/bin/env node
// The one comparison of API Maker with Supabase : each story is told to both sides at the same time, and every answer compared.
//
//   node run.mjs                     every story, against both sides (supabase.sh up and engine.sh up first)
//   node run.mjs auth realtime       these stories
//   node run.mjs --record            keep what Supabase answered, in recorded/<story>.json
//   node run.mjs --replay            tell the stories to the engine alone, compared with what is recorded : no Supabase needed
//   AM_COMPAT_RANDOM=6000 AM_COMPAT_SEED=5   more random requests than the 600 of the stories which make some, and other ones
//   --show                           print the answers which differ ; --all : print the ones which are different on purpose too
//   --offline                        leave out the stories which need the Internet (functions whose packages are fetched)
//
// different.json names the steps which differ on purpose, each with its reason : they count for nothing here. A step it names which
// does not differ any more is said too. Where Supabase refuses and the engine lets somebody in, the reason has to begin with
// « Allowed : » : such a step is never one of many. Ends with 1 when anything else differs.
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { asked, begins, watch } from './kit/asked.mjs'
import { start } from './settings.mjs'
import { dir, Side, sorted } from './side.mjs'
import { versions } from './versions.mjs'

const at = (name) => new URL(name, import.meta.url)
const options = new Set(process.argv.slice(2).filter((word) => word.startsWith('--')))
const named = process.argv.slice(2).filter((word) => !word.startsWith('--'))
const stories = readdirSync(at('stories/')).filter((file) => file.endsWith('.mjs')).map((file) => file.slice(0, -4)).filter((story) => !named.length || named.includes(story)).sort()
const different = JSON.parse(readFileSync(at('different.json'), 'utf8'))
const replay = options.has('--replay')
let wrong = 0
// (What a run which was stopped left behind goes first.)
for (const name of replay ? ['engine'] : ['supabase', 'engine']) await new Side(name, 'none').forgetBuckets(true).catch((error) => console.error(`${name} : its buckets stay (${error.message})`))
watch()
// What Supabase answers is kept from one which was just started : each story leaves traces, and `--replay` is told to a fresh engine.
const fresh = join(dir, 'supabase.fresh')
if (options.has('--record') && !existsSync(fresh)) console.error('This Supabase was told stories before : keep what it answers from a fresh one (supabase.sh down, supabase.sh up) before you count on it.')
if (!replay) rmSync(fresh, { force: true })

/** Where two answers part, with a little of what is around it. */
function parting(theirs, ours) {
  const [a, b] = [theirs ?? '(nothing)', ours ?? '(nothing)'].map((answer) => String(answer).replaceAll('\\"', '"').replaceAll('\\\\"', '"'))
  let from = 0, to = 0
  while (from < a.length && from < b.length && a[from] === b[from]) from++
  while (to < a.length - from && to < b.length - from && a.at(-1 - to) === b.at(-1 - to)) to++
  const part = (text) => `${from > 90 ? '…' : ''}${text.slice(Math.max(0, from - 90), from)}⟦${text.slice(from, Math.min(text.length - to, from + 420))}⟧${text.slice(text.length - to, text.length - to + 40)}`
  return [part(a), part(b)]
}

/** Whether Supabase refused what the engine did. */
const allowsMore = (theirs, ours) => { const status = (answer) => { try { return JSON.parse(answer).status } catch { return undefined } }; return status(theirs) >= 400 && status(ours) < 300 }

for (const story of stories) {
  const began = Date.now()
  const { default: tell, settings, internet } = await import(at(`stories/${story}.mjs`))
  if (internet && options.has('--offline')) { console.log(`${story} : left out, it needs the Internet (--offline)`); continue }
  const run = `r${Date.now().toString(36)}`; begins(run)
  const file = at(`recorded/${story}.json`)
  const names = replay ? ['engine'] : ['supabase', 'engine']
  if (settings) start(names, settings)
  const sides = replay ? [null, new Side('engine', run)] : [new Side('supabase', run), new Side('engine', run)]
  await Promise.all(sides.map(async (side) => {
    if (!side) return
    try { await tell(side) } catch (error) { side.note('the story itself', `it broke : ${error.stack ?? error}`) } finally { side.close() }
  }))
  const all = [...asked]
  if (settings) start(names)
  await Promise.all(sides.map((side) => side?.forgetBuckets().catch((error) => console.error(`  ${story} : its buckets stay (${error.message})`))))
  if (replay && !existsSync(file)) { console.log(`${story} : nothing is recorded (node run.mjs ${story} --record)`); wrong++; continue }
  const theirs = replay ? JSON.parse(readFileSync(file, 'utf8')).steps : Object.fromEntries(sides[0].steps.map(({ step, answer }) => [step, answer]))
  const ours = Object.fromEntries(sides[1].steps.map(({ step, answer }) => [step, answer]))
  const known = different[story] ?? {}, steps = [...new Set([...Object.keys(theirs), ...Object.keys(ours)])]
  const why = (step) => known[step] ?? Object.entries(known).find(([name]) => name.endsWith('*') && step.startsWith(name.slice(0, -1)))?.[1]
  const differ = steps.filter((step) => theirs[step] !== ours[step]), allowed = differ.filter((step) => allowsMore(theirs[step], ours[step]) && !why(step)?.startsWith('Allowed : '))
  const unknown = differ.filter((step) => !why(step) || allowed.includes(step))
  const settled = Object.keys(known).filter((name) => !name.endsWith('*') && steps.includes(name) && !differ.includes(name))
  console.log(`${story} : ${steps.length - differ.length} of ${steps.length} the same, ${differ.length - unknown.length} different on purpose, ${unknown.length} wrong (${((Date.now() - began) / 1000).toFixed(0)} s)`)
  if (allowed.length) console.log(`  Supabase refuses, and API Maker does it (say « Allowed : » and why in different.json, or refuse it) : ${allowed.join(' ; ')}`)
  if (settled.length) console.log(`  the same now, take them out of different.json : ${settled.join(' ; ')}`)
  if (options.has('--show') || options.has('--all')) {
    for (const step of options.has('--all') ? differ : unknown) {
      const [a, b] = parting(theirs[step], ours[step])
      console.log(`- ${step}${why(step) ? ` (${why(step)})` : ''}\n    Supabase  ${a}\n    API Maker ${b}`)
    }
  }
  wrong += unknown.length
  if (options.has('--record') && !replay) {
    // (A scene of a story says that it broke as the story does.)
    const broke = Object.entries(theirs).find(([, answer]) => String(answer).startsWith('it broke : '))
    if (broke) throw new Error(`${story} broke on Supabase, nothing is recorded : ${broke.join(' ')}`)
    mkdirSync(at('recorded/'), { recursive: true })
    writeFileSync(file, `${JSON.stringify({ services: versions.services, steps: theirs }, null, 1)}\n`)
    // What it asked, for the lists of what Supabase has (surface.mjs).
    const list = at('recorded/asked.json'), kept = existsSync(list) ? JSON.parse(readFileSync(list, 'utf8')) : {}
    writeFileSync(list, `${JSON.stringify(sorted({ ...kept, [story]: all.sort() }), null, 1)}\n`)
  }
}
process.exit(wrong ? 1 : 0)
