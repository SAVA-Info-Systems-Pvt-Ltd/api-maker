// What a function finds around it : asked by the story `functions`.
import data from './data.json' with { type: 'json' }
import { word } from '../_shared/words.ts'
import { Buffer } from 'node:buffer'
import { createHash } from 'node:crypto'
import { join } from 'node:path'

enum Color { Red = 'red' }
const early = await Promise.resolve('awaited at the top')
class Once { #hidden = 1; get hidden() { return this.#hidden } [Symbol.dispose]() { ended.push('disposed') } }
const ended: string[] = []

const probes: Record<string, () => unknown> = {
  'a shared file': () => word,
  'a JSON file': () => data,
  'an enum': () => Color.Red,
  'awaited at the top': () => early,
  'private fields, using': () => { { using once = new Once(); ended.push(String(once.hidden)) } return ended.splice(0) },
  'its address': () => new URL(import.meta.url).protocol,
  'a file beside it': () => Deno.readTextFile(new URL('./words.txt', import.meta.url)),
  'a file beside it, at once': () => Deno.readTextFileSync(new URL('./words.txt', import.meta.url)),
  'a file which is not there': () => Deno.readTextFile(new URL('./none.txt', import.meta.url)),
  'a file of the machine': async () => { await Deno.readTextFile('/etc/shadow'); return 'read' },
  'a file for a while': async () => { const file = `/tmp/${crypto.randomUUID()}.txt`; await Deno.writeTextFile(file, 'kept'); const text = await Deno.readTextFile(file); await Deno.remove(file); return text },
  'a file made for a while': async () => { const file = await Deno.makeTempFile(); await Deno.writeTextFile(file, 'kept'); return Deno.readTextFile(file) },
  'a program': async () => { const { success } = await new Deno.Command('ls').output(); return success },
  'a name of the environment': () => { Deno.env.set('OF_THE_FUNCTION', '1'); const said = Deno.env.get('OF_THE_FUNCTION'); Deno.env.delete('OF_THE_FUNCTION'); return [said, Deno.env.get('OF_THE_FUNCTION') ?? null, Deno.env.has('SUPABASE_URL')] },
  'what a secret is': () => [Deno.env.get('OF_THE_PROJECT'), Deno.env.get('OF_A_FILE')],
  'keys, by name': () => [JSON.parse(Deno.env.get('SUPABASE_PUBLISHABLE_KEYS') ?? '{}'), JSON.parse(Deno.env.get('SUPABASE_SECRET_KEYS') ?? '{}')].map((keys) => Object.entries(keys).map(([name, key]) => [name, String(key).slice(0, 5)])),
  'the keys tokens are checked with': () => (JSON.parse(Deno.env.get('SUPABASE_JWKS') ?? '{}').keys ?? []).map((key: { kty: string; alg: string }) => [key.kty, key.alg]),
  'the name of the function': () => Deno.env.get('SUPABASE_FUNCTION_SLUG') ?? null,
  'the runtime': () => ({ EdgeRuntime: typeof EdgeRuntime, waitUntil: typeof EdgeRuntime?.waitUntil, Supabase: typeof (globalThis as { Supabase?: { ai: { Session: unknown } } }).Supabase?.ai?.Session, agent: /^(Deno|SupabaseEdgeRuntime)/.test(navigator.userAgent) }),
  'the web': () => ['fetch', 'Request', 'FormData', 'WebSocket', 'ReadableStream', 'CompressionStream', 'crypto', 'structuredClone', 'URLPattern', 'BroadcastChannel', 'EventSource', 'caches', 'localStorage', 'performance', 'WebAssembly', 'Worker', 'AbortSignal', 'Intl', 'Temporal', 'alert'].filter((name) => name in globalThis),
  'a hash': async () => [createHash('sha256').update('a').digest('hex').slice(0, 8), Buffer.from(await crypto.subtle.digest('SHA-256', new TextEncoder().encode('a'))).toString('hex').slice(0, 8), join('a', '..', 'b')],
  'a WebAssembly': async () => { const module = await WebAssembly.instantiate(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, 1, 7, 1, 96, 2, 127, 127, 1, 127, 3, 2, 1, 0, 7, 7, 1, 3, 97, 100, 100, 0, 0, 10, 9, 1, 7, 0, 32, 0, 32, 1, 106, 11])); return (module.instance.exports.add as (a: number, b: number) => number)(2, 3) },
  'modules of Node': async () => { const found = []; for (const name of ['fs', 'path', 'crypto', 'buffer', 'stream', 'events', 'util', 'url', 'http', 'https', 'zlib', 'os', 'process', 'timers', 'async_hooks', 'child_process', 'net', 'tls', 'dns', 'worker_threads', 'querystring', 'assert', 'perf_hooks', 'string_decoder']) { try { await import(`node:${name}`); found.push(name) } catch { /* not there */ } } return found },
  'who it asks': async () => { const got = await fetch(`${Deno.env.get('SUPABASE_URL')}/rest/v1/shelves?select=id&limit=1`, { headers: { 'accept-profile': 'probe', apikey: Deno.env.get('SUPABASE_ANON_KEY')!, authorization: `Bearer ${Deno.env.get('SUPABASE_ANON_KEY')}` } }); await got.body?.cancel(); return got.status },
  'who it asks, as the server': async () => { const got = await fetch(`${Deno.env.get('SUPABASE_URL')}/auth/v1/admin/users?per_page=1`, { headers: { apikey: Deno.env.get('SUPABASE_SERVICE_ROLE_KEY')!, authorization: `Bearer ${Deno.env.get('SUPABASE_SERVICE_ROLE_KEY')}` } }); await got.body?.cancel(); return got.status },
  'an answer packed': async () => { const packed = new Response('packed '.repeat(100)).body!.pipeThrough(new CompressionStream('gzip')); return (await new Response(packed.pipeThrough(new DecompressionStream('gzip'))).text()).length },
  'time': () => [new Intl.DateTimeFormat().resolvedOptions().timeZone, new Date(0).toLocaleDateString('de-DE')],
}

Deno.serve(async (request) => {
  const wanted = new URL(request.url).searchParams.get('probe')
  if (!wanted) return Response.json(Object.keys(probes))
  try {
    return Response.json({ found: (await probes[wanted]()) ?? null })
  } catch (error) {
    return Response.json({ refused: (error as Error).name })
  }
})
