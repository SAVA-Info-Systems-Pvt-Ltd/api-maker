// Which line of the lists (crates/am-supabase/surface) a story asks : a line which says `same` and which no story asks is no more than a
// claim. Read from what `run.mjs --record` keeps : what was asked (recorded/asked.json), and the steps with their answers.
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { read } from './lists.mjs'

const folder = new URL('./recorded/', import.meta.url)
/** The lists a story can prove. The settings are followed by the engine's own tests, the methods of the clients by the tests of the clients. */
export const PROVED = ['auth', 'storage', 'realtime', 'functions', 'data_api', 'cli']
const STORIES = { data_api: ['data_api', 'data_api_relations', 'data_api_settings', 'grammar', 'gateway', 'outage'], functions: ['functions', 'functions_packages', 'gateway'] }

const escaped = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
/** An address of a list (`GET /object/{bucket}/{name}`) below its service, as a pattern of what was asked. */
const address = (name, service, more = {}) => new RegExp(`^${escaped(name).replace(/ \//, ` /${service}/v1/`).replace(/\\\{(\w+)\\\}/g, (_, part) => more[part] ?? '[^/]+')}$`)

/** What each action of S3 is as a request. */
const S3 = {
  ListBuckets: /^GET \S+\/s3\/?$/, CreateBucket: /^PUT \S+\/s3\/[^/?]+$/, HeadBucket: /^HEAD \S+\/s3\/[^/?]+$/, DeleteBucket: /^DELETE \S+\/s3\/[^/?]+$/,
  GetBucketLocation: /^GET \S+\?location$/, GetBucketVersioning: /^GET \S+\?versioning$/, PutBucketVersioning: /^PUT \S+\?versioning$/, GetBucketLifecycleConfiguration: /^GET \S+\?lifecycle$/, PutBucketLifecycleConfiguration: /^PUT \S+\?lifecycle$/, DeleteBucketLifecycle: /^DELETE \S+\?lifecycle$/,
  ListObjects: /^GET \S+\/s3\/[^/?]+$/, ListObjectsV2: /^GET \S+\/s3\/[^/?]+\?list-type$/, PutObject: /^PUT \S+\/s3\/[^/?]+\/[^?]+$/, PostObject: /^POST \S+\/s3\/[^/?]+$/, GetObject: /^GET \S+\/s3\/[^/?]+\/[^?]+$/, HeadObject: /^HEAD \S+\/s3\/[^/?]+\/[^?]+$/,
  GetObjectAttributes: /^GET \S+\?attributes$/, GetObjectTagging: /^GET \S+\?tagging$/, CopyObject: /^storage x-amz-copy-source:/, DeleteObject: /^DELETE \S+\/s3\/[^/?]+\/[^?]+$/, DeleteObjects: /^POST \S+\?delete$/,
  CreateMultipartUpload: /^POST \S+\/s3\/[^/?]+\/\S+\?uploads$/, UploadPart: /^PUT \S+\?partNumber&uploadId$/, UploadPartCopy: /^storage x-amz-copy-source:/, CompleteMultipartUpload: /^POST \S+\?uploadId$/, AbortMultipartUpload: /^DELETE \S+\?uploadId$/, ListMultipartUploads: /^GET \S+\/s3\/[^/?]+\?uploads$/, ListParts: /^GET \S+\?uploadId$/,
}

/** What the words of the lists of functions and of the Data API look like in the steps of their stories. */
const WORDS = {
  functions: {
    'a path below the function': /^GET \/functions\/v1\/[^/]+\/./m, verify_jwt: /unauthorized/i, 'verify_jwt = false': /\/functions\/v1\/open/, 'a WebSocket': /a WebSocket/, 'a stream': /stream/, 'Deno.serve': /\/functions\/v1\/runtime/, 'export default { fetch }': /\/functions\/v1\/exported/,
    'EdgeRuntime.waitUntil': /later/, beforeunload: /beforeunload|later/, 'npm: packages': /\/functions\/v1\/packages/, 'jsr: packages': /\/functions\/v1\/packages/, 'https: modules': /\/functions\/v1\/packages/, 'import maps, deno.json': /\/functions\/v1\/(packages|moved-entry)/, static_files: /static|words\.txt|file/i,
    'header x-region': /^functions x-region:/m, 'header x-sb-error-code': /sb-error-code/,
  },
  data_api: {
    'select a column': /select=[a-z_]+/, 'select *': /select=\*/, 'select alias:column': /select=[^&\n]*[a-z_]+:[a-z_]+/, 'select column::type': /::/, 'select column->json': /->[a-z0-9"]/i, 'select column->>text': /->>/, 'select relation(…)': /select=[^&\n]*[a-z_]\(/, 'select alias:relation(…)': /[a-z_]+:[a-z_]+\(/, 'select relation!hint(…)': /![a-z_]+\(/, 'select relation!inner(…)': /!inner/, 'select relation!left(…)': /!left/, 'select ...spread(…)': /\.\.\.[a-z]/,
    'select count()': /count\(\)/, 'select sum()': /\.sum\(\)/, 'select avg()': /\.avg\(\)/, 'select min()': /\.min\(\)/, 'select max()': /\.max\(\)/, 'select computed column': /select=[^&\n]*shout/, 'select computed relation': /good_reviews|main_author/,
    'order asc': /order=[^&\n]*\.asc/, 'order desc': /\.desc/, 'order nullsfirst': /nullsfirst/, 'order nullslast': /nullslast/, 'order relation(column)': /order=[^&\n]*[a-z_]+\([a-z_]+\)/, 'order json path': /order=[^&\n]*->/,
    'Prefer: timezone': /^rest prefer: timezone=/m, 'Prefer: max-affected': /^rest prefer: max-affected=/m, 'Accept: a type of a function (domain)': /^rest accept: (text\/html|image\/|application\/vnd\.(?!pgrst))/m, 'Accept: a type of an aggregate': /aggregate|\/twkb|\.pages/, 'role settings': /statement_timeout|role/,
    Range: /^rest range:/m, 'Range-Unit': /^rest range-unit:/m, 'Accept-Profile': /^rest accept-profile:/m, 'Content-Profile': /^rest content-profile:/m, Authorization: /^rest authorization:/m, apikey: /^rest apikey:/m,
  },
}

/** Whether what a line of a list names is in what was asked. */
function isAsked(list, name, asked, lines, text) {
  if (list === 'cli') return lines.some((line) => line === `command ${name}` || line.startsWith(`command ${name} `))
  if (list === 'auth') return lines.some((line) => address(name, 'auth').test(line))
  if (list === 'storage' && name.startsWith('S3 ')) { const is = S3[name.slice(3)]; return !!is && lines.some((line) => is.test(line)) }
  if (list === 'storage') return lines.some((line) => address(name, 'storage', { bucket: '(?!(?:public|authenticated|sign|info|upload|list|list-v2)/)[^/]+', name: '.+' }).test(line))
  if (list === 'realtime') return asked.has(name) || lines.some((line) => address(name, 'realtime').test(line))
  if (list === 'functions' && /^[A-Z]+$/.test(name)) return lines.some((line) => line.startsWith(`${name} /functions/v1/`))
  const word = WORDS[list]?.[name]
  if (word) return word.test(text)
  if (name.startsWith('env ')) return text.includes(name.slice(4))
  if (/^(Prefer|Accept|Content-Type): /.test(name)) return new RegExp(`^rest ${escaped(name.toLowerCase())}(\\+\\w+)?(;|$)`, 'm').test(text)
  if (/^[A-Z]+ \//.test(name)) return lines.some((line) => address(name, 'rest', { table: '(?!rpc/)[^/]+' }).test(line))
  if (/^(PGRST|request\.|response\.|pgrst\.)/.test(name)) return new RegExp(`${escaped(name)}\\b`).test(text)
  // The grammar : a parameter (`limit=`, `books.limit=`), an operator (`=eq.`, `not.eq.`, `eq(any).`), a list of conditions (`or=(`, `or(`).
  const said = escaped(name)
  return new RegExp(`(^|[?&. ])${said}=|[=.,(]${said}[.(]|=${said}(&|$|\\n)|[=.]${said}($|[&\\n ,)])`, 'm').test(text)
}

/** What was recorded, read once : nothing is there yet, `null`. */
const recorded = (() => {
  const file = new URL('asked.json', folder)
  if (!existsSync(file)) return null
  const steps = Object.fromEntries(readdirSync(folder).filter((name) => name.endsWith('.json') && name !== 'asked.json').map((name) => [name.slice(0, -5), JSON.parse(readFileSync(new URL(name, folder), 'utf8')).steps]))
  // The functions and policies of the project ask the database as well, each time a story comes by.
  const migrations = new URL('./project/supabase/migrations/', import.meta.url), sql = readdirSync(migrations).map((name) => readFileSync(new URL(name, migrations), 'utf8')).join('\n')
  const lines = [...new Set([...Object.values(JSON.parse(readFileSync(file, 'utf8'))).flat(), ...[...sql.matchAll(/realtime\.\w+/g)].map(([name]) => `sql ${name}`)])], texts = {}
  for (const list of PROVED) texts[list] = [...lines, sql, ...(STORIES[list] ?? Object.keys(steps)).flatMap((story) => Object.entries(steps[story] ?? {}).flat())].join('\n')
  return { asked: new Set(lines), lines, texts }
})()

/** Whether a story asked what a line of a list names. */
export const asksIt = (list, name) => isAsked(list, name, recorded.asked, recorded.lines, recorded.texts[list] ?? '')

/** How a line says that a story can not ask it, and what holds it instead. */
const HELD = "Held by the engine's own tests : "
/** The lines of the lists which say `same` and which no story asked. Nothing is recorded yet : `null`. */
export const unproved = () => recorded && PROVED.flatMap((list) => read(list).filter((line) => line.state === 'same' && !line.said.startsWith(HELD) && !asksIt(list, line.name)).map((line) => `${list}.txt : ${line.name} says \`same\`, and no story asks it`))
