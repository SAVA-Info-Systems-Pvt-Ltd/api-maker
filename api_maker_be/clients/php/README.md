<!-- names:title -->
# sava-info-systems/api-maker-client : PHP
<!-- /names:title -->

Keep your Supabase client of PHP, and run your project on the API Maker engine of your app's `api_maker/` folder.

<!-- names:install -->
From Packagist :

```sh
composer require sava-info-systems/api-maker-client
```
<!-- /names:install -->

```php
$folder = \ApiMaker\Engine::localFolder(getenv('SUPABASE_URL'));   // null : a URL of another machine
$engine = \ApiMaker\Engine::open($folder);
$tasks = $engine->request('GET', '/rest/v1/tasks?select=id,title', ['apikey' => getenv('SUPABASE_ANON_KEY')])->json();
```

- For a local URL, the engine of `./api_maker` runs inside the process of PHP, through the extension `ffi` : each
  request is a call of the engine's library, answered on the thread which calls, never HTTP. The keys stay yours :
  the engine takes the same ones.
- `$engine->request()` (REST, Storage, Auth, the APIs of the project), `sys()` (a call of `g.sys`), the sockets of
  Realtime (`socket()`, `send()`, `next()`, `drop()`), and `guzzleHandler()` for a client built on Guzzle 7 :
  `new \GuzzleHttp\Client(['handler' => \GuzzleHttp\HandlerStack::create($engine->guzzleHandler())])`.
- `Engine::localFolder($url, ['engine' => 'auto' | 'local' | 'remote' | 'off', 'project' => './api_maker'])` and
  `Engine::open($folder, ['listen' => false])` : only when the defaults do not fit. `listen` opens the ports of the
  project too (its API, its admin panel) : one process of a machine may.
- One engine for a folder in a process : it stays between the requests of a worker of PHP-FPM, and stops with the
  process ; a program of the command line closes it as it ends. Where `ffi.enable=preload` (PHP-FPM), call
  `\ApiMaker\Engine::preload()` in the file of `opcache.preload`, or set `ffi.enable=true`.
- `API_MAKER=off` : the URL as it is, plain Supabase, in one variable.
- The library of the engine : `AM_ENGINE_LIBRARY`, else next to `AM_ENGINE_PATH` or to `api_maker_be` on the `PATH`,
  else the engine package of the machine in `node_modules`.

## `$g` : the calls of the code of API Maker

`$g->sys` of a custom API, in the app : the same calls and answers, each with named arguments of PHP (`ApiMaker\Am`,
written from `types.ts`, in a namespace of its own : an app's own classes stay its own).

```php
$g = \ApiMaker\G::create();   // the engine of ./api_maker, in this process : nothing is reached before the first call
$notes = $g->sys->db->gen->getAllGen('supabase', 'postgres', 'public.notes', sort: '-id', limit: 10);
$notes[0]->text;
$g->sys->db->gen->queryByStreamGen(['instance' => 'supabase', 'database' => 'postgres', 'collection' => 'public.notes'], function ($row) {});
$g->sys->cache->setKey('greeting', 'hello', 60);
```

- With a local URL or none, each call is a call of the library of the engine of `./api_maker`, with no key.
  `G::create(['url' => …, 'key' => …])` (or `SUPABASE_URL` and `SUPABASE_SECRET_KEY`) reaches an engine of another
  machine over HTTP, with the project's secret key. `$g` is for a server. A call which fails throws
  `\ApiMaker\Am\AmErrors`.
- A table made by a migration has no schema of API Maker : its calls are the ones of `$g->sys->db->gen`.
- It needs the extension `ffi` of PHP for the engine of the folder, and `curl` for an engine of another machine.

The package runs on PHP 8.1 and later. The rules are the ones of every adapter of API Maker (`clients/spec`). Tests :
`composer install && composer test` (PHPUnit 10.5 to 13, the one of your PHP) ; on a real engine in the process with
`AM_TEST_LIBRARY_PROJECT` and `AM_TEST_G_PROJECT` (an api_maker folder) and `AM_ENGINE_LIBRARY=<libam_engine>`.
