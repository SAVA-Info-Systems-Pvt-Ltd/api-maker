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
$url = \ApiMaker\Engine::engineUrl(getenv('SUPABASE_URL'));
// Give $url to your Supabase client of PHP (PostgREST, Storage, Auth), with your Supabase keys.
```

- For a local URL, the engine of `./api_maker` is attached first (started when it does not run), and its address is
  given back. The keys stay yours : the engine takes the same ones.
- `Engine::engineUrl($url, ['engine' => 'auto' | 'local' | 'remote' | 'off', 'project' => './api_maker'])` : only when
  the defaults do not fit.
- `API_MAKER=off` : the URL as it is, plain Supabase, in one variable.
- The engine : `AM_ENGINE_PATH` (an `api_maker_be` program), else `api_maker_be` on the `PATH`, else `npx api-maker`.

The package runs on PHP 8.1 and later. The rules are the ones of every adapter of API Maker (`clients/spec`). Tests :
`composer install && composer test` (PHPUnit 10.5 to 13, the one of your PHP).
