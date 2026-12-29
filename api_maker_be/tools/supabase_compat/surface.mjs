// The lists of what Supabase has (crates/am-supabase/surface) : are they whole and well written ?
//
//   node tools/supabase_compat/surface.mjs                      the lists alone : their states, what is still open, and whether a story
//                                                               asked each line which says `same`
//   node tools/supabase_compat/surface.mjs --sources=<folder>   beside Supabase's sources : what is new there, what is gone
//
// <folder> holds the sources as `watch.mjs` fetches them : auth, storage, postgrest, realtime, supabase-js, config.v1.json.
import { faults, NAMES, read, STATES } from './lists.mjs'
import { unproved } from './proofs.mjs'
import * as sources from './sources.mjs'

const folder = process.argv.find((word) => word.startsWith('--sources='))?.slice('--sources='.length)
let wrong = NAMES.flatMap(faults), open = 0
for (const name of NAMES) {
  const lines = read(name), count = (state) => lines.filter((line) => line.state === state).length
  open += count('open')
  console.log(`${name.padEnd(9)} ${String(lines.length).padStart(4)} : ${STATES.filter(count).map((state) => `${count(state)} ${state}`).join(', ')}`)
}
/** Whether a name is one of a line : `*` is any name, at the end one or more. */
const isOf = (line, name) => {
  const [a, b] = [line.split('.'), name.split('.')]
  return a.every((part, at) => (part === '*' ? b[at] !== undefined : part === b[at])) && (a.length === b.length || (a.at(-1) === '*' && b.length > a.length))
}
/** The part of a name the sources name, for the lists which say more than they do. */
const named = { storage: (name) => !name.startsWith('S3 ') && !/^GET \/(status|version|\.well-known)/.test(name) && !name.includes('/upload/resumable/sign'), data_api: (name) => /^[a-z]+$|^Prefer: |^PGRST/.test(name) && !/^(select|order|limit|offset|columns|on_conflict|and|or|is|in|isdistinct|apikey|Prefer: (timezone|max-affected))$/.test(name) }
for (const name of folder ? NAMES : []) {
  const found = sources[name]?.(folder)
  if (!found) continue
  // (What is asked of one address in several ways has a line for each : `POST /token?grant_type=password`.)
  const lines = read(name), is = (line, one) => (name === 'settings' ? isOf(line.name, one) || line.name === `${one}.*` : line.name.split('?')[0] === one)
  const isNew = found.filter((one) => !one.startsWith('S3 file ') && !lines.some((line) => is(line, one)))
  const keeps = named[name] ?? (() => name !== 'settings' && name !== 'realtime')
  const gone = lines.filter((line) => !line.name.includes('*') && keeps(line.name) && !found.some((one) => is(line, one)))
  wrong.push(...isNew.map((one) => `${name}.txt : Supabase has ${one}, and the list does not say what is done with it`), ...gone.map((line) => `${name}.txt : ${line.name} is not in Supabase's sources`))
}
// (A line which is `same` is one a story asked both sides : recorded/ says what was asked.)
const claims = unproved()
if (claims) wrong.push(...claims)
if (open) console.log(`${open} still open`)
if (wrong.length) { console.error(wrong.join('\n')); process.exit(1) }
console.log(folder ? 'Everything of the sources is in the lists.' : 'The lists are well written.')
