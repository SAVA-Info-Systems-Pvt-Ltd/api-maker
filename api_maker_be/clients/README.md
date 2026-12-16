# The clients of API Maker

An app keeps its Supabase SDK and runs on the API Maker engine of its `api_maker/` folder. JavaScript has a whole
client (supabase-js, with the engine attached) ; every other language keeps its own Supabase SDK and adds a small
adapter, which attaches the engine and gives its address. Every client is published under one name, from
[`names.json`](names.json) :

<!-- names:packages -->
| Language | Registry | Package | Install |
|---|---|---|---|
| [JavaScript and TypeScript](js) | npm | `@sava-info-systems/api-maker-client` | `npm install @sava-info-systems/api-maker-client` |
| [Python](python) | PyPI | `api-maker-client` | `pip install api-maker-client` |
| [Go](go) | Go modules | `github.com/sava-info-systems/api-maker-client/v4` | `go get github.com/sava-info-systems/api-maker-client/v4` |
| [Rust](rust) | crates.io | `api-maker-client` | `cargo add api-maker-client` |
| [C# and .NET](csharp) | NuGet | `api-maker-client` | `dotnet add package api-maker-client` |
| [Kotlin and Java](kotlin) | Maven Central | `dev.apimaker:api-maker-client` | `implementation("dev.apimaker:api-maker-client:4.7.0")` |
| [PHP](php) | Packagist | `sava-info-systems/api-maker-client` | `composer require sava-info-systems/api-maker-client` |

The engine of the machine : `@sava-info-systems/api-maker` (npm).
The Go module is published from `https://github.com/sava-info-systems/api-maker-client.git`, the PHP package from `https://github.com/sava-info-systems/api-maker-client-php.git`.
<!-- /names:packages -->

## The names

[`names.json`](names.json) holds the names of the clients, once. `python3 clients/names.py` writes
them into every file which says them : the manifests, the names in the code, the first lines of each README.
`python3 clients/names.py check` says which file is not in step (the release runs it, and refuses clients which are
not) ; `python3 clients/names.py show` lists the packages and how each is installed.

What an app writes does not follow the name of the package : the module of Python and the crate of Rust (`api_maker_client`),
the namespace of C# and PHP (`ApiMaker`), the package of Kotlin and Java (`dev.apimaker`) and of Go (`apimaker`).

## The rules and the tests

Every adapter makes the same decisions in the same order : [`spec`](spec/README.md) holds them, and the cases every
suite runs. The release packs each client for its registry : `scripts/release/clients.sh`.

From the root of the repository : `python3 -m unittest clients/test_names.py` (names.py),
`python3 -m unittest scripts/release/test_clients.py` (clients.sh and the publish-clients.sh it writes). Each client has
its own suite : see its README.
