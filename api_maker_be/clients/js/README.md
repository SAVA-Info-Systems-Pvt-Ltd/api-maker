<!-- names:title -->
# @sava-info-systems/api-maker-client : JavaScript and TypeScript
<!-- /names:title -->

supabase-js, with API Maker as the engine. The same client : `createClient(url, key, options)` takes supabase-js's
arguments and gives supabase-js's client. In Node.js, Bun and Deno, the first `createClient` of a local URL runs the engine of the
app's `api_maker/` folder inside the app's process : supabase-js's requests (its `fetch`) and its Realtime (its
transport) reach it by calls of the engine's library, never over HTTP. In a browser, a worker or an edge runtime it is
supabase-js against the URL it is given.

<!-- names:install -->
```sh
npm install @sava-info-systems/api-maker-client
```

```ts
import { createClient } from '@sava-info-systems/api-maker-client'

const supabase = createClient(process.env.SUPABASE_URL!, process.env.SUPABASE_ANON_KEY!)
```
<!-- /names:install -->

- `apiMaker: { engine: 'auto' | 'local' | 'remote' | 'off', project: './api_maker', listen: false }` : only when the
  defaults do not fit. `listen` opens the ports of the project too (its API, its admin panel) : one process of a
  machine may (a cluster of Node.js runs an engine in each process).
- `API_MAKER=off` : plain supabase-js against `SUPABASE_URL` : back to Supabase in one variable. A URL of another
  machine is reached over HTTP.
- `API_MAKER=local` : the engine of the folder whatever the URL, as `engine: 'local'` in the code. For an app which renders
  on its server, next to its engine : the server and the browsers have one public URL, and the server asks its own process.
- On Deno : `deno add npm:<this package>`, and `--allow-ffi --allow-read --allow-env` beside the permissions of your app.
  The library is loaded into the process, so the permissions of Deno do not hold the engine.
- The library of the engine (`libam_engine`, and `am_engine.node` next to it) comes with the engine package ;
  `AM_ENGINE_LIBRARY` names another one. One engine for a folder in a process ; it stops with the process. Its log :
  `api_maker/.run/app.log`.
- `AM_ENGINE_PATH` : run another `api_maker_be` program than the one of the engine package, for `npx api-maker`.
- `API_MAKER_SHADOW=1` (or `apiMaker: { shadow: true }`) : shadow mode. Supabase answers the app as before ; each
  read is tried on the engine of `./api_maker` too, and what differs shows on the page Shadow mode of the panel.
- `npx api-maker supabase status -o env`, `npx api-maker supabase gen types typescript`, `npx api-maker dev` : the
  engine's commands (`npx api-maker project --help` lists them).

## `/ssr` : Next.js, SvelteKit, Nuxt, Remix, Astro

`@supabase/ssr`, which keeps the session in cookies, with the same engine under it. An app which uses it changes the name in
its imports, and this package is the only one it needs (`@supabase/ssr` and supabase-js come with it, in versions which fit) :

```ts
import { createServerClient } from '@sava-info-systems/api-maker-client/ssr'      // was : '@supabase/ssr'

const supabase = createServerClient(process.env.NEXT_PUBLIC_SUPABASE_URL!, process.env.NEXT_PUBLIC_SUPABASE_ANON_KEY!, {
    cookies: { getAll: () => cookieStore.getAll(), setAll: all => all.forEach(({ name, value, options }) => cookieStore.set(name, value, options)) },
})
```

On the server the requests of the app stay in its process, as with `createClient` ; in a browser and on an edge runtime it is
`@supabase/ssr` itself. The `apiMaker` options and `API_MAKER=off` are the same.

On a server on the Internet the URL is a public name, and the server of the app would ask it over HTTP too. Set `API_MAKER=local` (and
`API_MAKER_PROJECT=/path/to/api_maker`, when the app starts in another folder) where the app runs next to its engine.

An app which wants the versions of supabase-js and `@supabase/ssr` it has keeps them with `overrides` in its `package.json`
(`resolutions` for Yarn, `pnpm.overrides` for pnpm). Then nothing changes but the engine under them.

## `g` : the calls of the code of API Maker

`g.sys` of a custom API, a hook or a scheduler, in the app : the same calls, the same arguments, the same answers.

```ts
import { createG } from '@sava-info-systems/api-maker-client/g'

const g = createG()     // the engine of ./api_maker, in this process : nothing is reached before the first call
const notes = await g.sys.db.gen.getAllGen({ instance: 'supabase', database: 'postgres', collection: 'public.notes' })
notes[0].created_at     // a Date, as in a custom API
await g.sys.db.gen.queryByStreamGen({ instance: 'supabase', database: 'postgres', collection: 'public.notes' }, async row => {})
await g.sys.system.executeQuery({ instance: 'supabase', database: 'postgres', query: { text: 'select now()' } })
await g.sys.cache.setKey('greeting', 'hello', 60)
```

- `g` is for code on a server, never in a browser.
- In Node.js, Bun and Deno, with a local URL or none, each call is a call of the library of the engine of `./api_maker`, in the
  process, with no key : the engine `createClient` runs. `createG({ url, key })` (or `SUPABASE_URL` and
  `SUPABASE_SECRET_KEY`) reaches an engine of another machine with the project's **secret key** : any runtime with
  `fetch` (Node.js, Bun, Deno, an edge function).
- A call which fails throws the list of its errors (`errors[0].message`), as in a custom API.
- Types : `g.sys` is `IAMGlobalSys` of `@sava-info-systems/api-maker-client/types` (the declarations of API Maker).
  The rows of your tables, from the `Database` of `supabase gen types typescript` :

  ```ts
  import type { SupabaseTables } from '@sava-info-systems/api-maker-client/g'
  import type { Database } from './api_maker/types/database.types'

  declare module '@sava-info-systems/api-maker-client/types' {
      interface IAMDatabaseTables extends SupabaseTables<Database> {}
  }
  ```
- A table made by a migration has no schema of API Maker : its calls are the ones of `g.sys.db.gen` (`getAllGen`…), as
  `/rest/v1` makes them. `g.sys.db.getAll` and the others take a table whose schema the admin panel saved.

## Source on GitHub

<!-- github:repositories -->
<table>
  <tr>
    <td width="33%" valign="top">
      <a href="https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker"><b>⚙️ api-maker</b></a><br/>
      <sub>The engine (Rust) and the admin panel (Angular), open source.</sub><br/><br/>
      <a href="https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker"><img src="https://img.shields.io/github/stars/SAVA-Info-Systems-Pvt-Ltd/api-maker?style=flat-square&logo=github&label=stars&color=0C53A4" alt="GitHub stars of api-maker"/></a>
    </td>
    <td width="33%" valign="top">
      <a href="https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker-docs"><b>📚 api-maker-docs</b></a><br/>
      <sub>The documentation at docs.apimaker.dev: fix a page, add an example.</sub><br/><br/>
      <a href="https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker-docs"><img src="https://img.shields.io/github/stars/SAVA-Info-Systems-Pvt-Ltd/api-maker-docs?style=flat-square&logo=github&label=stars&color=0C53A4" alt="GitHub stars of api-maker-docs"/></a>
    </td>
    <td width="33%" valign="top">
      <a href="https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker-website"><b>🌐 api-maker-website</b></a><br/>
      <sub>The website at apimaker.dev.</sub><br/><br/>
      <a href="https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker-website"><img src="https://img.shields.io/github/stars/SAVA-Info-Systems-Pvt-Ltd/api-maker-website?style=flat-square&logo=github&label=stars&color=0C53A4" alt="GitHub stars of api-maker-website"/></a>
    </td>
  </tr>
</table>

<p>⭐ A star helps other developers find API Maker. Found a bug or have an idea? <a href="https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker/issues/new/choose">Open an issue</a>.</p>
<!-- /github:repositories -->

Tests : `npm test` (Node.js 18 or newer). The types of `g` and of `/ssr` : `AM_TEST_TYPESCRIPT=<a typescript package> npm test`. On a
real engine in the process : `AM_TEST_LIBRARY_PROJECT=<api_maker folder> AM_TEST_G_PROJECT=<api_maker folder>
AM_ENGINE_LIBRARY=<libam_engine> AM_ENGINE_ADDON=<am_engine.node> node --test test/library.test.js test/ssr.test.js test/g.live.test.js`.
