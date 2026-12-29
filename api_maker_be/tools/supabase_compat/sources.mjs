// What Supabase has, read from its own sources : the settings, the addresses of Auth and Storage, the grammar of PostgREST, the
// messages of Realtime, every public method of supabase-js. Each gives names as the lists of crates/am-supabase/surface write them.
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'

const text = (...path) => readFileSync(join(...path), 'utf8')
const files = (folder, end) => readdirSync(folder).flatMap((name) => {
  const path = join(folder, name)
  return statSync(path).isDirectory() ? files(path, end) : name.endsWith(end) ? [path] : []
})
const once = (names) => [...new Set(names)]

/** The code without its comments, its texts kept. */
const bare = (code) => code.replace(/("(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|`(?:[^`\\]|\\.)*`)|\/\*[\s\S]*?\*\/|\/\/[^\n]*/g, (_, kept) => kept ?? ' ')

/** What stands between a bracket and the one which closes it ; `at` is the place of the first. */
function inside(code, at, open, close) {
  let depth = 0
  for (let i = at; i < code.length; i++) {
    if (code[i] === open) depth++
    if (code[i] === close && --depth === 0) return code.slice(at + 1, i)
  }
  return ''
}

/** The names of the public methods and calls which stand in the body of a class or an interface. */
function members(body) {
  const names = []
  let depth = 0, i = 0
  const word = /[A-Za-z_$][\w$]*/y
  const skipTo = (at, open, close) => at + inside(body, at, open, close).length + 2
  while (i < body.length) {
    const letter = body[i]
    if ('"\'`'.includes(letter)) { i++; while (i < body.length && body[i] !== letter) i += body[i] === '\\' ? 2 : 1; i++; continue }
    if ('{(['.includes(letter)) depth++
    if ('})]'.includes(letter)) depth--
    word.lastIndex = i
    const found = depth === 0 && !/[\w$.]/.test(body[i - 1] ?? ' ') ? word.exec(body) : null
    if (!found) { i++; continue }
    let after = i + found[0].length
    const before = body.slice(Math.max(body.lastIndexOf('\n', i), body.lastIndexOf(';', i), body.lastIndexOf('}', i)) + 1, i)
    while (/\s/.test(body[after] ?? '')) after++
    if (body[after] === '<') { after = skipTo(after, '<', '>'); while (/\s/.test(body[after] ?? '')) after++ }
    if (body[after] === '?') after++
    const isCall = body[after] === '(' || (/^\s*$/.test(before) && /^:\s*(?:\{\s*)?(?:<[^(]*>)?\(/.test(body.slice(after, after + 200)))
    const isHidden = /\b(private|protected|get|set|return|new|await|throw|if|for|while|switch)\b/.test(before) || /=|\?|=>/.test(before)
    if (isCall && !isHidden && !found[0].startsWith('_') && !['constructor', 'if', 'for', 'while', 'switch', 'catch', 'return', 'super', 'function', 'typeof', 'import'].includes(found[0])) names.push(found[0])
    i = body[after] === '(' ? skipTo(after, '(', ')') : i + found[0].length
  }
  return names
}

/** Where a person finds each class of the client. A class which is not here is one the client keeps for itself. */
const PLACES = {
  'supabase-js': { SupabaseClient: '' },
  'postgrest-js': { PostgrestQueryBuilder: 'from().', PostgrestFilterBuilder: 'from().', PostgrestTransformBuilder: 'from().', PostgrestBuilder: 'from().' },
  'auth-js': {
    GoTrueClient: 'auth.', GoTrueAdminApi: 'auth.admin.', GoTrueAdminMFAApi: 'auth.admin.mfa.', GoTrueAdminOAuthApi: 'auth.admin.oauth.', GoTrueAdminCustomProvidersApi: 'auth.admin.customProviders.', GoTrueAdminPasskeyApi: 'auth.admin.passkey.',
    GoTrueMFAApi: 'auth.mfa.', AuthMFARecoveryCodesApi: 'auth.mfa.recoveryCodes.', AuthOAuthServerApi: 'auth.oauth.', AuthPasskeyApi: 'auth.passkey.',
  },
  'storage-js': {
    StorageClient: 'storage.', StorageBucketApi: 'storage.', StorageFileApi: 'storage.from().', BlobDownloadBuilder: 'storage.from().download().', StorageAnalyticsClient: 'storage.analytics.', StorageVectorsClient: 'storage.vectors.',
    VectorBucketScope: 'storage.vectors.from().', VectorBucketApi: 'storage.vectors.', VectorIndexApi: 'storage.vectors.from().', VectorDataApi: 'storage.vectors.from().index().',
  },
  'realtime-js': { RealtimeClient: 'realtime.', RealtimeChannel: 'channel().', RealtimePostgresFilterBuilder: 'changes filter.' },
  'functions-js': { FunctionsClient: 'functions.' },
}

export function client(sources) {
  const root = existsSync(join(sources, 'supabase-js', 'packages')) ? join(sources, 'supabase-js', 'packages', 'core') : null
  if (!root) return null
  const names = []
  for (const [pack, places] of Object.entries(PLACES)) {
    for (const file of files(join(root, pack, 'src'), '.ts')) {
      const code = bare(readFileSync(file, 'utf8'))
      for (const found of code.matchAll(/(?:class|interface)\s+(\w+)/g)) {
        const place = places[found[1]]
        // (The body begins at the first `{` which is not of a type of its head.)
        let at = found.index + found[0].length, angle = 0
        while (at < code.length && (code[at] !== '{' || angle > 0)) { if (code[at] === '<') angle++; if (code[at] === '>' && code[at - 1] !== '=') angle--; at++ }
        if (place !== undefined) names.push(...members(inside(code, at, '{', '}')).map((name) => place + name))
      }
    }
  }
  return once(names)
}

export function settings(sources) {
  const file = ['config.v1.json', join('cli', 'config.schema.json')].map((name) => join(sources, name)).find(existsSync)
  if (!file) return null
  const schema = JSON.parse(readFileSync(file, 'utf8')), defs = schema.$defs ?? schema.definitions ?? {}, names = []
  const real = (part) => { while (part?.$ref) part = defs[part.$ref.split('/').pop()]; return part }
  const walk = (part, path) => {
    part = real(part)
    if (!part || typeof part !== 'object' || path.length > 9 || path[0] === 'remotes') return path[0] === 'remotes' && path.length === 1 ? names.push('remotes') : undefined
    let inner = false
    for (const one of [part, ...['anyOf', 'oneOf', 'allOf'].flatMap((key) => (part[key] ?? []).map(real))]) {
      for (const [key, value] of Object.entries(one.properties ?? {})) { inner = true; walk(value, [...path, key]) }
      for (const value of Object.values(one.patternProperties ?? {})) { inner = true; walk(value, [...path, '*']) }
      if (one.additionalProperties && typeof one.additionalProperties === 'object') { inner = true; walk(one.additionalProperties, [...path, '*']) }
      if (real(one.items)?.properties) { inner = true; walk(one.items, path) }
    }
    if (!inner) names.push(path.join('.'))
  }
  walk(schema, [])
  return once(names)
}

/** The routes of GoTrue : `r.Route("/x", func(r) { r.Get("/y", …) })`. */
export function auth(sources) {
  const file = join(sources, 'auth', 'internal', 'api', 'api.go')
  if (!existsSync(file)) return null
  const code = text(file), names = [], above = [''], marks = []
  let depth = 0
  for (const found of code.slice(code.indexOf('func NewAPIWithVersion')).matchAll(/\.\s*Route\("([^"]+)", func\([^)]*\) \{|\.\s*(Get|Post|Put|Delete|Patch|Head|Options)\("([^"]+)"|\{|\}|"(?:[^"\\]|\\.)*"|`[^`]*`|\/\/[^\n]*/g)) {
    if (found[1]) { marks.push(++depth); above.push(above.at(-1) + found[1]) } else if (found[2]) names.push(`${found[2].toUpperCase()} ${(above.at(-1) + found[3]).replace('//', '/').replace(/\/$/, '')}`)
    else if (found[0] === '{') depth++
    else if (found[0] === '}') { if (marks.at(-1) === depth) { marks.pop(); above.pop() } if (--depth < 0) break }
  }
  return once(names).map((name) => name.replace(/ \/(ServiceProviderConfig|ResourceTypes|Schemas)$/, ' /scim/v2/$1'))
}

/** The routes of storage-api, each folder of them below its part of the address. */
export function storage(sources) {
  const root = join(sources, 'storage', 'src', 'http', 'routes')
  if (!existsSync(root)) return null
  const below = { bucket: '/bucket', object: '/object', render: '/render/image', cdn: '/cdn', health: '/health', iceberg: '/iceberg', vector: '/vector', tus: '/upload/resumable' }, names = []
  for (const [part, path] of Object.entries(below)) {
    if (!existsSync(join(root, part))) continue
    for (const file of files(join(root, part), '.ts').filter((name) => !name.includes('.test.'))) {
      const code = bare(readFileSync(file, 'utf8'))
      for (const found of code.matchAll(/\b(?:fastify|f)\s*\.\s*(get|post|put|delete|head|patch|options)\s*(?=[<(])/g)) {
        let at = found.index + found[0].length
        if (code[at] === '<') at += inside(code, at, '<', '>').length + 2
        const path_ = /^\s*\(\s*['"]([^'"]*)['"]/.exec(code.slice(at, at + 300))?.[1]
        if (path_ === undefined) continue
        const rest = path_.replace(/:bucketName|:bucketId/g, '{bucket}').replace(/\/\*$/, part === 'tus' ? '/{id}' : '/{name}').replace(/^\/$/, '')
        names.push(['iceberg', 'vector'].includes(part) ? `* /${part}` : `${found[1].toUpperCase()} ${path}${rest}`)
      }
    }
  }
  const commands = join(root, 's3', 'commands')
  for (const file of existsSync(commands) ? readdirSync(commands).filter((name) => name.endsWith('.ts') && !name.includes('.test.')) : []) names.push(`S3 file ${file.replace('.ts', '')}`)
  return once(names)
}

/** The filters, the preferences and the codes of PostgREST. */
export function data_api(sources) {
  const root = join(sources, 'postgrest', 'src', 'library', 'PostgREST')
  if (!existsSync(root)) return null
  const query = text(root, 'ApiRequest', 'QueryParams.hs'), prefer = text(root, 'ApiRequest', 'Preferences.hs'), names = []
  for (const found of query.matchAll(/try \(string "([a-z]+)" \$> (?:Op|Filter)\w+\)|string "([a-z]+)" \$> (?:Op|Filter)\w+/g)) names.push(found[1] ?? found[2])
  for (const found of prefer.matchAll(/toHeaderValue \w+ = "([a-z-]+=[a-z-]+)"/g)) names.push(`Prefer: ${found[1]}`)
  const errors = files(root, '.hs').filter((name) => /Error/.test(name)).map((name) => readFileSync(name, 'utf8')).join('\n').replace(/^\s*--.*$/gm, '')
  for (const found of errors.matchAll(/"?(PGRST(?:\d{3}|X00))\b/g)) names.push(found[1])
  return once(names)
}

/** The addresses, the messages and the options of a channel of Realtime. */
export function realtime(sources) {
  const root = join(sources, 'realtime', 'lib', 'realtime_web')
  if (!existsSync(root)) return null
  const names = [], router = text(root, 'router.ex')
  for (const found of router.matchAll(/\b(get|post)\("(\/(?:broadcast|ping)[^"]*)"/g)) names.push(`${found[1].toUpperCase()} /api${found[2].replace(/:(\w+)/g, '{$1}')}`)
  for (const found of text(root, 'channels', 'realtime_channel.ex').matchAll(/def handle_in\("(\w+)"/g)) names.push(...(found[1] === 'presence' ? ['message presence track', 'message presence untrack'] : [`message ${found[1]}`]))
  const payloads = join(root, 'channels', 'payloads'), fields = (name) => [...text(payloads, `${name}.ex`).matchAll(/field :(\w+)/g)].map((found) => found[1])
  names.push(...fields('broadcast').map((name) => `config broadcast.${name}`), 'config broadcast.replay', ...fields('presence').map((name) => `config presence.${name}`), ...fields('config').map((name) => `config ${name}`))
  if (existsSync(join(payloads, 'postgres_changes_options.ex'))) names.push(...fields('postgres_changes_options').map((name) => `config postgres_changes_options.${name}`))
  return once(names)
}
