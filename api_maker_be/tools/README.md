# Tools

What is run after a change of something a kept file is made from, so the server carries what its sources say, and the
loads a release is trained on. Nothing of this folder is needed to build, run or test API Maker.

## Assets of the server

A tool is run from the root of the repository, as its first lines say.

| Tool | What it writes | When it is run |
|---|---|---|
| `js/compile_types.sh` | `crates/am-sandbox/assets/javascript/types.js` : the declarations of API Maker (`crates/am-core/assets/standalone/am-types/types.ts`) compiled, for `require('types')` in the runner of JavaScript ; and the same declarations, enums and calls of `g.sys` in the client of JavaScript (`clients/g_library.py`). | After `types.ts` changes : `cargo test` fails until then. |
| `js/bundle_local_client.sh` | `crates/am-core/assets/standalone/localClient.js` : the local client (`local-client/`), bundled. | After the source of the local client changes : `cargo test` fails until then. |
| `js/bundle_js_libraries.mjs` * | `crates/am-tools/assets/*.js.br` : quicktype-core and postman-code-generators, for QuickJS in the program `am_tools`. `AM_BUNDLE_LIST=<folder>` lists what each bundle is made of. | To take a library at another version. |
| `js/copy_editor_types.sh` * | `editor-types.json.br` : the declarations of Node.js (`@types/node`) for the code editors. | To take `@types/node` at another version. |

\* runs packages of npm :

```sh
cd tools && npm install        # once : the packages of package.json, at the versions the kept files were made with
```

`package.json` pins every package exactly, and `.npmrc` keeps the install scripts of the packages from running
(`postman-code-generators` would install each of its generators with packages of its own). A tool finds its packages
by itself (`tools/node_modules`). The other tools need Node.js or cargo only.

The `overrides` of `package.json` take newer releases of what `postman-collection` asks for in old ones with known flaws,
and the ones of `local-client/package.json` do so for jest : `npm audit` has nothing to say of either. Try them without
their `overrides` when they move to another version.

The other assets are kept as they are. `ajv_schemas.json`, `api_lists.json`, `default_content.json`,
`index_messages.json`, `messages.json`, `model_indexes.json`, `models.json`, `routes.json` and `sample_data.json` of
`crates/am-core/assets`, and `crates/am-sandbox/assets/javascript/mock-methods.json` (the methods a test case can
mock), are data of this repository : they are changed where they are. Four were read once from a package of npm or
from Node.js, and change only with it : `crates/am-core/assets/faker_table.json` (`@faker-js/faker` 7.6.0),
`crates/am-edge/assets/mime_types.json` (`mime` 3.0.0), `crates/am-value/assets/time_zone_names.json` (the names
Node.js 22.17.0 prints the time zones by : ICU 77.1, tz 2025b) and the compiler of TypeScript of `crates/am-tsc/assets`
(`@ts-morph/common` 0.22.0 : TypeScript 5.3).

## Recorded data of the tests

The data the tests hold the Rust code to (`tests/data` of the crates) was recorded once, from libraries of npm at the
versions internal/README.md names. It is kept as it is : no change of this repository makes it stale.

Two files are of what the program `am_tools` is built from, and are recorded again when that moves to another version :
`crates/am-tsc/tests/data/vectors.json` (the `ts` of every vector given to `swc.transform` of the `@swc/core` the
swc crates of `Cargo.toml` belong to) and `crates/am-tools/tests/data/vectors.json` (the inputs of every vector given,
in Node.js, to the functions the entries of `js/bundle_js_libraries.mjs` are made of, with the packages of
`tools/node_modules`). The first lines of `node_vectors.rs` of each crate say which versions the kept file is of.

## Loads of a release

`scripts/release/pgo.sh` builds a release with a profile of its runs (PGO) : it starts a server on scratch databases,
`bench/setup.mjs` makes an account with its data there, `bench/pgo_train.mjs` is the load the server is trained on and
`bench/pgo_train_agents.mjs` the one of the agent libraries (custom APIs which run on the machine of the server).
`bench/pgo_train_engine.mjs` is the load of the library of the engine : Node.js loads it as the client of JavaScript
does, on a project of Supabase whose tables `bench/pgo_train_engine.sql` makes. The first lines of each file say what
its `BENCH_…` and `PGO_…` variables are. They run packages of npm too (`npm install`, above).
