# The comparison with Supabase

API Maker answers as Supabase does. This folder proves it : it asks both the same things, at the same time, and compares every
answer : its status, the words beside it, the headers which count, the body with its fields in their order. What it is compared with is
named in `versions.json` : one version of Supabase's command line, with the services that one starts.

It needs Node.js 24, Docker and a built engine (`cargo build -p api-maker-be -p am-tools`). Pictures are made smaller by `am_tools`,
which LLVM has to build : one built by Cranelift (the default of a debug build here) ends at the first JPEG.
`CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm` builds both so, as `scripts/test-all/run.sh` does, and `AM_TOOLS_PROGRAM` names another
`am_tools` than the one beside the engine.

## The normal run : no Supabase needed

What Supabase answered is kept in `recorded/`. The engine is told the same stories and must answer the same :

```bash
tools/supabase_compat/engine.sh up
```

```bash
node tools/supabase_compat/run.mjs --replay
```

```bash
tools/supabase_compat/engine.sh down
```

`scripts/test-all/run.sh supabase` does these three, the check of the lists, and the suite of a whole app
(`tools/supabase_to_api_maker_project`). It is a stage of `run.sh all`, and `release.sh` asks whether it passed for the code which is
released.

## Against a running Supabase

```bash
tools/supabase_compat/supabase.sh up
```

```bash
node tools/supabase_compat/run.mjs --show
```

| Command | What it does |
| --- | --- |
| `run.mjs auth s3` | These stories only |
| `run.mjs --show` | Prints the answers which differ (`--all` : the ones which differ on purpose too) |
| `run.mjs --record` | Keeps what Supabase answered, and what was asked. From a Supabase which was just started (`supabase.sh down`, `up`) : a story leaves traces, and the test run asks an engine which has none |
| `run.mjs --offline` | Leaves out the stories which fetch packages from the Internet |
| `AM_COMPAT_RANDOM=6000 run.mjs grammar` | More random requests than the 600 of a normal run (`AM_COMPAT_SEED` : other ones) |

Both sides have a project of their own on ports of their own (`21400` to `21411`, `21500` to `21511`), databases included. A
Supabase or an API Maker which runs on this machine is left alone.

Two checkouts are compared at the same time when each engine has a place of its own : `AM_COMPAT_PORTS=23` moves it to `23500` to `23511`,
with the provider of sign-ins at `23600`, and ends the names of its containers and its folder with `-23` (`place.mjs`). Give it to every
command of a run. `scripts/test-all/env.sh` sets it for `run.sh supabase`. The real Supabase stays at `21400` : it is there once.

## Supabase's own tests

`node clients.mjs get` fetches `supabase-js` and the tests of Realtime at the versions of `versions.json`, `node clients.mjs` runs
them against API Maker as they are : `postgrest-js`, `storage-js`, `auth-js`, `supabase-js`, `functions-js`, Realtime.

## What is where

| File | What it holds |
| --- | --- |
| `project/` | The Supabase project both sides are made from : settings, migrations, functions, templates |
| `stories/*.mjs` | What is asked, a story for each part. `side.ask(step, method, path)` asks and notes the answer |
| `kit/` | What stories share : people, a provider of sign-ins, a client of S3, SAML, passkeys, the command lines |
| `recorded/*.json` | What Supabase answered at each step, and `asked.json` : what was asked |
| `different.json` | The steps which differ on purpose, each with its reason. A step it names which is the same again is said |
| `versions.json` | The versions of Supabase |
| `place.mjs` | Where the engine stands on this machine : its ports and the names of its containers |
| `catalogs.mjs` | Makes the data of the unit tests of `gen types` anew : what a database says, and the types Supabase writes for it |
| `migrations.mjs` | Makes the steps the services of Supabase take to bring their schemas up to date |
| `forget.mjs` | Removes the restore points the imports of a run made : they are kept in the folder of the person |
| `../../crates/am-supabase/surface/*.txt` | Everything Supabase has, a line for each thing, with what API Maker does with it |

`node surface.mjs` checks the lists : a line which says `same` must be one a story asked, a line which says anything else must say
why. With `--sources=<folder>` it reads Supabase's own sources, and says what is new there.

## When something is missing or wrong

1. Find the family it belongs to. A header of one address is a header of every address ; an operator belongs to a filter, an
   ordering and an embedded table.
2. Write its line in the list of `surface/` (`open`), and ask it in a story. Both sides are asked, so the right answer is not a guess.
3. Change the engine until the step is the same. An answer which is different on purpose goes into `different.json` with its reason, and
   on the page of the docs.
4. `run.mjs <story> --record`, set the line to `same`, `surface.mjs`. Before a commit : both sides fresh, every story recorded, then a
   fresh engine and `run.mjs --replay`.

## A new version of Supabase

`node watch.mjs` says whether there is one. `--sources` says what is new in its sources, `--compare` tells every story to it. Then
the versions go into `versions.json`, the steps its services take to bring their schemas up to date come from `node migrations.mjs`, and
every story is recorded again.
