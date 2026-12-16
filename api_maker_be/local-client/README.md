# The local client of API Maker

The program an account runs next to its git repository : it keeps the files of the repository in sync with the server
over a web socket (`npm run start` of the repository) and runs the test cases of the account (`npm run test`).

`npm run test` merges the folder with the server first, as `npm run start` does when it starts (the server wins on the
first sync of a folder, a newer change wins later), and waits until the server saved what was sent : the test cases
which run are the ones of the folder. It does not sync when `npm run start` runs in the same folder
(`.local-client/running.json` names its process), nor with `--no-sync`. The settings come from `local-client.config.js`,
or from the variables `AM_WEB_SOCKET_URL`, `AM_SYNC_TOKEN` and `AM_ADMIN_USER_PATH` (a CI job), which win over the
file. The exit code is 0 when everything passed, 1 when a test failed, 2 when the run did not complete.

This folder is its source. The server carries it as one file, bundled with what it imports
(`crates/am-core/assets/standalone/localClient.js`), and writes that file into the repository of every account as
`localClient.js`.

| File | What it is |
|---|---|
| `local-client.ts` | The local client. |
| `local_client_utils/sync-merge.ts` | The two way merge of a full sync. |
| `local_client_utils/test-run.ts` | `npm run test` : arguments, the report, coverage as lcov. |
| `local_client_utils/chokidar`, `readdirp` | The file watcher, vendored (MIT, see their `LICENSE`), so the local client needs no `npm install`. |
| `shared/` | The declarations of a test run the local client shares with the admin panel (copies of `ITestRun.ts`, `ETestRun.ts`, `ETestCaseType.ts` of the admin panel). |
| `*.test.ts` | Its tests (jest). |

## After a change

```sh
npm install        # once : jest and TypeScript, for the tests only
npm test
../tools/js/bundle_local_client.sh     # writes the bundle the server carries
```

A test of the server (`standalone::tests::the_local_client_of_the_program_is_its_source_bundled`) fails while the
bundle is not this source bundled. The bundle is made by the server's own compiler of TypeScript (`am-tsc`), as an
installation makes it : nothing of npm takes part in it.
