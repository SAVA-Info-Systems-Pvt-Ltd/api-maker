// The restore points an import made of a copy of a project : they are kept in the folder of the person who runs it, not in the copy, so
// they would stay when the copy goes.
//   node forget.mjs <the program of the engine> <the api_maker folder of the copy>
import { spawnSync } from 'node:child_process'
import { rmdirSync, rmSync } from 'node:fs'
import { dirname } from 'node:path'

export function forget(engine, project) {
  const { stdout } = spawnSync(engine, ['project', 'supabase', 'restore', '--list', '--json', `--dir=${project}`], { encoding: 'utf8' })
  let points = []
  try { points = JSON.parse(stdout) } catch {}
  // (`<restore points>/<project>/<time>` : the folder of the project goes with its last one.)
  for (const { path } of points) { rmSync(path, { recursive: true, force: true }); try { rmdirSync(dirname(path)) } catch {} }
}

if (import.meta.filename === process.argv[1]) forget(...process.argv.slice(2, 4))
