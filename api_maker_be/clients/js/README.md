<!-- names:title -->
# @sava-info-systems/api-maker-client : JavaScript and TypeScript
<!-- /names:title -->

supabase-js, with API Maker as the engine. The same client : `createClient(url, key, options)` takes supabase-js's
arguments and gives supabase-js's client. In Node.js, the first `createClient` of a local URL starts the engine of
the app's `api_maker/` folder (or finds the one running) ; in a browser, a worker or an edge runtime it is supabase-js
against the URL it is given.

<!-- names:install -->
```sh
npm install @sava-info-systems/api-maker-client
```

```ts
import { createClient } from '@sava-info-systems/api-maker-client'

const supabase = createClient(process.env.SUPABASE_URL!, process.env.SUPABASE_ANON_KEY!)
```
<!-- /names:install -->

- `apiMaker: { engine: 'auto' | 'local' | 'remote' | 'off', project: './api_maker' }` : only when the defaults do not
  fit.
- `API_MAKER=off` : plain supabase-js against `SUPABASE_URL` : back to Supabase in one variable.
- `AM_ENGINE_PATH` : run another `api_maker_be` program than the one of the engine package.
- `API_MAKER_SHADOW=1` (or `apiMaker: { shadow: true }`) : shadow mode. Supabase answers the app as before ; each
  read is tried on the engine of `./api_maker` too, and what differs shows on the page Shadow mode of the panel.
- `npx api-maker supabase status -o env`, `npx api-maker supabase gen types typescript`, `npx api-maker dev` : the
  engine's commands (`npx api-maker project --help` lists them).

Tests : `npm test` (Node.js 18 or newer).
