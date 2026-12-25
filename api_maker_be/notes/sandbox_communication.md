# Communication between the server and its sandboxes

How the server runs the code of the accounts (hooks, custom APIs, schedulers, event listeners, token
generators, process initializers, test cases), and who answers what that code asks of `g.sys`.

## The rule

1. **The server answers every HTTP request.**
2. **Code which needs a sandbox runs in the container of its account.** The server sends the code and the request as
   one `run` frame, and gets what the code left back as one `done` frame.
3. **What that code asks of `g.sys` is answered inside the container, by the agent.** `g.sys.db.getAll(...)` is a
   function call into the agent, which reads the database itself. No frame goes to the server, and the server does no
   work for the call.

This is the only way it works. No setting turns the agent off or changes who answers.

Code marked `runOnNativeProcess` follows the same rule without a container : it runs in a runner on the machine of the
server (one per runtime, shared by every account), and that runner loads the agent library built for that machine
(see [The native process](#the-native-process)).

### When the server answers a `g.sys` call instead

| Case | Why |
|---|---|
| A run which collects code coverage, and the code of a test case | The mocks of the test and the counts of the run are with the server. |
| A database the container does not reach (a certificate file, a firewall) | The agent finds that out with one connection, and asks the server for this call (`agent.sys`). It looks again after a minute. The call goes as it was made : the arguments as the text the runner wrote them in, put into the frame untouched (`Calls::call_written`, `Backend::ask_written`). The agent keeps no copy of them for that. |
| A sandbox whose image has no agent library, or one built from other sources than the server | The server writes a warning in its log. Build the libraries (below) to end it. |
| A runner of the machine of the server for which no library of its language was found for that machine, or only one of other sources | The server writes a warning in its log. On a Mac : `cargo build --profile fast -p am-napi -p am-ffi` (below). |

TypeScript which needs nothing of a sandbox (**lean code**) is not in this table because it never reaches a
container : the server runs it in its own process, with QuickJS (`crates/am-core/src/lean.rs`). Its `g.sys` reads
are made by the server. `sandbox.codeInServer: false` sends that code to its sandbox as well.

## The pieces

| Piece | Where | What it does |
|---|---|---|
| **Server** | `crates/am-server`, `crates/am-core` | Answers requests. Starts the sandboxes and sends them code (`am-core/src/code.rs`). |
| **Launcher** | `crates/am-agent`, the program `/opt/am/agent` in every image | Listens on port 4632 (and on a Unix socket, `/run/am/s`, when the server shares a folder with the container). Starts one runner per connection and gives it the connection as its input and output. |
| **Runner** | `crates/am-sandbox/assets/<language>` | A process of the runtime of the code : Node.js, Bun or Deno. Runs the code and gives it `g`. |
| **Agent** | `crates/am-embed`, with `am-core` inside | API Maker itself, loaded into the process of the runner. Connects to the main database, to Redis and to the databases of the instances, and answers `g.sys`. |

The agent is the library of the core (`libam_agent.so`), with a thin door Node.js, Bun and Deno load. The server puts them
next to the runner when it builds an image :

| Runtimes | Loaded through | Crate | File |
|---|---|---|---|
| Node.js, Bun, Deno | Node-API (NAPI-RS) | `am-napi` | `am_agent.node` |
| (the core the door loads) | functions of C | `am-ffi` | `libam_agent.so` |

## A request, step by step

```text
client ──HTTP──► server                                   container of the account
                   │ checks the caller, finds the code       ┌──────────────────────────────────────┐
                   │ ── run {id, category, codes, req} ────► │ runner : runs the code               │
                   │                                         │    g.sys.db.getAll(...)              │
                   │        (nothing crosses here)           │       │ function call               │
                   │                                         │       ▼                              │
                   │                                         │ agent : reads the database ──► DB    │
                   │ ◄── done {id, req, res} ─────────────── │ runner : what the code left          │
client ◄──HTTP── server                                      └──────────────────────────────────────┘
```

- A frame is 4 bytes (its length, big endian) and that many bytes of UTF-8 JSON, both ways.
- Hooks and code which follow each other in the same sandbox go in one `run`.
- The server puts `category` in a `run` to say that the agent may answer its calls (`Calls::category`,
  `crates/am-core/src/sys.rs`). It leaves it out for a test case and for a run which collects coverage : the runner
  then sends each call to the server as a `call` frame, answered with a `result` frame.
- The agent makes `g.sys` of a run from the frame of that run, the first time its code asks for something
  (`crates/am-embed/src/lib.rs`, `calls_of_frame`).
- A call which runs code itself (the hooks of the table it reads, a custom API it calls) runs that code in the same
  runner. Code which can not run there (another language or runtime, another group of sandboxes,
  `runOnNativeProcess` for the agent of a sandbox, code of a sandbox for the agent of the machine) the agent asks the
  server to run (`agent.run`).
- The functions of a schema are JavaScript : the runner calls them. Nothing goes to the server for them.

## How a sandbox starts

1. The server builds the image of the environment (runtime, version, packages) with the launcher, the runner and the
   agent library in it, and starts a container. Nothing else of API Maker is in the image : not the server, not the
   admin panel. The launcher is the program of the container ; a program which is not it (the server, linked
   dynamically ; an agent library, which carries the name of its sources) is never taken for it
   (`am_sandbox::agent::refusal`).
2. It connects (the Unix socket of the sandbox first, then the address of the container, then the published port)
   and sends `{t:'open', language}`. The launcher starts the runner on that connection.
3. The runner loads its agent library and hands it the connection : from then on Rust reads and writes the frames.
4. `{t:'hello', v}` is answered with `{t:'hello', v, runtime, agent:<build>, ...}`.
5. The server sends `{t:'agent', brief, sandbox}` : its settings, and what the sandbox is. The agent connects to the
   main database and to Redis, and answers `{t:'agent', ok:true}`. What the settings place on `127.0.0.1` or
   `localhost` the agent reaches on the machine of the server (the gateway of its network, else
   `host.docker.internal`).
6. Runs follow.

## The native process

Code marked `runOnNativeProcess` runs in a runner the server starts on its own machine : one per runtime, shared by
every account (`crates/am-sandbox/src/native.rs`). It has an agent as a sandbox has one :

1. The first code of a runtime starts its runner. The server hands it the agent library of its kind built for this
   machine, by the variable the runner reads in the place of the file next to it (`AM_AGENT_ADDON`).
2. `{t:'hello', v}` is answered with `agent:<build>` as in a sandbox, and the server sends
   `{t:'agent', brief, sandbox:{account:'', environment:'', runtime, port:0, native:true}}`.
3. The agent connects to the main database and to Redis from the machine of the server, and answers
   `{t:'agent', ok:true}`. It works in the folder of the server (`appRoot` of the brief : the uploads are the
   server's), not in the one its runner works in. It serves every account : each `run` names its account
   (`adminPath`), and its calls are answered with `g.sys` of that run, for that account.
4. A call which runs other code runs it in the same runner when that code is marked `runOnNativeProcess` too and is of
   the same runtime ; anything else goes to the server (`agent.run`), which runs it where it belongs.
5. What the code prints goes to the log of the server, as before (`{t:'out', text}`) : this runner has no console of
   an account. `changed` and `settle` reach it as they reach the agents of the sandboxes.

The runners of Node.js, Bun and Deno work in the folder of the server (`appRoot` when it has a `node_modules`, else the
folder the server was started in) : the code finds the packages installed there.

The libraries for this machine are looked for once per kind (`am_sandbox::native::Cores`) : where `AM_NATIVE_CORE` (or
`--nativeCore`) says, else where the libraries of the sandboxes are when they are built for this machine (a release on
Linux : next to the server), else next to the server under the names cargo gives them (`libam_napi.dylib`, …). Only a
library for the system and the processor of this machine, of the sources of the server, is taken. A debug build of the
server (`target/debug`, the one an editor runs) looks in `target/fast` and `target/release` before its own folder :
built with the profile `dev`, an agent answers `g.sys` with nearly twice the processor time of an optimized one, and the
runners of the server would be slower than its sandboxes, whose libraries are optimized. The server says so in its log
when it loads a debug build. The addon of Node-API is loaded only from a `.node` : a library of another name is copied (`<temp>/api-maker/server-<port>/cores/`) under the name its runner takes. Without a
library, the runner works as before : it sends each call to the server as a `call` frame.

## Frames

| From | Frame | Meaning |
|---|---|---|
| server | `{t:'open', language}` | To the launcher : start a runner on this connection. (`{t:'ping'}` asks whether it is up.) |
| server | `{t:'hello', v}` | Answered with `{t:'hello', v, runtime, agent?, refs?, plain?, parts?}`. |
| server | `{t:'agent', brief, sandbox}` | Start the agent. Answered with `{t:'agent', ok}`. |
| server | `{t:'run', id, admin, adminPath, category?, codes, req, res, ...}` | Run this code. Answered with `{t:'done', id, req, res}` : the parts of `req` the code changed, and `res`. |
| server | `{t:'changed', collection?}` | API Maker's own data changed : the agent reads it again before the next run. |
| server | `{t:'settle', id}` | Finish what the answered calls left behind (logs, counts). Answered with `{t:'settled', id}`. |
| server | `{t:'ask', id, what, of}` | Do this where the code runs : an HTTP request of `callExternalApi`, rows of a stream, a schema function. Answered with `{t:'told', id, ...}`. |
| runner | `{t:'out', text}` | What the code printed, before the agent started. Afterwards the agent of a sandbox writes it to the console of the account itself ; the agent of a runner of the machine of the server keeps sending it, for the log of the server. |
| agent | `{t:'call', id, run:0, api:'agent.run' \| 'agent.sys', args}` | What the agent can not do where it is (see the table above). Answered with `{t:'result', id, ...}`. |
| runner | `{t:'call', id, run, api, args}` | A `g.sys` call of a run without `category`, or of a runner without an agent. Answered with `{t:'result', id, ok, value \| errors, logs}`. |

Values keep their kind in a frame (`{"$am":"d","v":…}` is a date, `o` an ObjectId, `u` `undefined` :
`crates/am-sandbox/src/value.rs`). A run marked `plain` is plain JSON both ways : code in a container sees a date
of its request as a text.

A list the code answers with which goes out to the caller as JSON (`Job::keeps_output`) is not read into values when
a runner of JavaScript wrote it : the list of a plain run is handed on as the text it is, the one of a run which is not
plain (a run on the machine of the server) is written from its text as the server writes the values it stands for
(`value::read_text`). Only what is not sure to be written so is read into values first.

A runner without an agent reads its own input and takes a run in parts (a frame which starts with `=`,
`Hello::parts` in `crates/am-sandbox/src/link.rs`). A runner with an agent is sent each run as one object.

A runner whose code did not end in time takes no more runs, and is let go once the runs on it are over
(`Link::hang_up_when_idle`). What the calls of those runs still ask of it (`ask` frames of `answer_call` : the rows of a
stream handed to a function which never gives back) is waited for 30 seconds more, no longer : the ask ends with « The
runner of the code is gone. », and the stream gives its cursor, its connection and its rows back. Before, such an ask
held the runner, and the last runner of a sandbox held the whole sandbox, for ever. What the server asks for no run
(`Link::there` : a request of HTTP which leaves from the machine of the runner) is waited for, however long it takes.

### The `http` ask

`callExternalApi` (`crates/am-core/src/system/external.rs`) does everything of a call itself, the same way wherever
the code runs : the form of the body, who asks, redirects, tries, how the answer is read, the file of a download. The
runner only sends one request and hands its answer over as it came :

| | |
|---|---|
| Asked | `{ method, url, headers, body, timeout }`. `bodyBase64` : the body as bytes, when it is no text (a file, a form of several parts) ; it is sent in the place of `body`. |
| Answered | `{ statusCode, headers, trailers, body }` when the body is UTF-8. `{ …, body: '', bodyBase64 }` when it is not : nothing of it is replaced. `unpacked: true` when the runner undid the `content-encoding` itself (`fetch`). |

`most` says the most bytes of the answer : the server, when it sends the request itself (`Here`), and the runner of
Rust read no more ; the answer of another runner is measured once it is there. `saveTo` (the file a download is
written to as it arrives) is for the server alone : a runner hands the body over, and the file is written from it.

## The agent libraries must match the server

A server starts only an agent built from its own sources (`crates/am-build` : a hash of the sources in every
program). It looks for the four files next to itself (where a release has them), then in `../sandbox/` of its own
folder (`target/sandbox/` in this repository).

```sh
scripts/dev/sandbox-core.sh     # builds the four libraries for Linux, inside Docker, into target/sandbox/
```

**Run it again after every change of the sources.** A library of other sources is left out, the server says so in
its log, and answers `g.sys` itself until the libraries are built again.

| Variable | Meaning |
|---|---|
| `AM_SANDBOX_CORE` (or `--sandboxCore`) | The folder of the four libraries, or the file of `am_agent.node`. |
| `AM_SANDBOX_CORE_ANY=1` | Take a library of any build. For who builds the two apart and knows they match. |
| `AM_NATIVE_CORE` (or `--nativeCore`) | The four libraries for the runners of the machine of the server (`runOnNativeProcess`), built for that machine : their folder, or the file of the addon of Node-API. |
| `AM_SANDBOX_AGENT` (or `--sandboxAgent`) | The launcher for the machine of the containers (`scripts/dev/sandbox-agent.sh`). A Mac and Windows take it, with the four libraries, from the sandbox package of their processor (`@sava-info-systems/api-maker-sandbox-linux-<arch>`). |
| `AM_AGENT_THREADS` | The threads of an agent (as many as the sandbox has processors, four at most). |
| `AM_SANDBOX_UNIX=0`, `AM_SANDBOX_DIRECT=0` | Reach the sandboxes by their ports only. |
| `AM_LOG=am_sandbox::frames=trace` | Log every frame, both ways. |

## Tests

| What | Where |
|---|---|
| The frames, the launcher, a real container | `crates/am-sandbox/tests` (`agent.rs`, `runner.rs`, `languages.rs`, `parts.rs`, `typed.rs`) |
| The runners of the machine of the server and their agent : the library handed, the agent started once for every account, `changed`, `settle` | `crates/am-sandbox/tests/native_agent.rs`, `crates/am-sandbox/src/native.rs` (which library is one for this machine) |
| The same with the real libraries, MongoDB and Redis : the code of two accounts per runtime, the server answers no call | `crates/am-core/src/native_agent_tests.rs` (`AM_TEST_MONGODB`, `AM_TEST_REDIS`, `AM_TEST_NATIVE_CORE`) |
| The folders those runners work in : the packages of the folder of the server for Node.js, Bun and Deno | `crates/am-sandbox/tests/native_folders.rs`, `crates/am-sandbox/src/native.rs` (`working_folder_of`) |
| The agent over a pipe | `crates/am-embed/src/tests.rs`, `crates/am-agent-c/tests` |
| The settings have no switch for the agent | `crates/am-settings/src/lib.rs`, `crates/am-core/src/agent.rs` |
| Every API through a running server and its sandboxes | `api-tests/` (`npm run test-single`) |
