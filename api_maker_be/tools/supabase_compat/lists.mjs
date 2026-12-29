// The lists of crates/am-supabase/surface : what Supabase has, one line for each thing, and what API Maker does with it.
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { join } from 'node:path'

export const FOLDER = fileURLToPath(new URL('../../crates/am-supabase/surface/', import.meta.url))
export const NAMES = ['settings', 'auth', 'data_api', 'storage', 'realtime', 'functions', 'client', 'cli']
export const STATES = ['same', 'local', 'different', 'absent', 'open']

/** The lines of a list : `{ name, state, said }`. (settings.txt writes the default of a setting after its name.) */
export function read(name) {
  const text = readFileSync(join(FOLDER, `${name}.txt`), 'utf8')
  return text.split('\n').map((line) => line.trim()).filter((line) => line && !line.startsWith('#')).map((line) => {
    const [named, state = '', ...said] = line.split(' | ')
    return { name: name === 'settings' ? named.split(' = ')[0] : named, state, said: said.join(' | ') }
  })
}

/** What is wrong with a list : a state there is none of, a thing which stands twice, one which is not told why. */
export function faults(name) {
  const lines = read(name), seen = new Set(), found = []
  for (const line of lines) {
    if (!STATES.includes(line.state)) found.push(`${name}.txt : ${line.name} : "${line.state}" is no state`)
    if (seen.has(line.name)) found.push(`${name}.txt : ${line.name} stands twice`)
    if (['different', 'absent', 'local'].includes(line.state) && !line.said) found.push(`${name}.txt : ${line.name} : say why`)
    seen.add(line.name)
  }
  return found
}
