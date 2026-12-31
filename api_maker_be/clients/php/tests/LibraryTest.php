<?php

declare(strict_types=1);

use ApiMaker\Engine;
use ApiMaker\EngineLibrary;
use ApiMaker\G;
use ApiMaker\Am\AmErrors;
use ApiMaker\Am\GetAll;
use PHPUnit\Framework\TestCase;

/**
 * The engine of a real project inside the process of PHP, as an app runs it : Supabase's REST, Storage, Auth and
 * Realtime by the calls of its library, `$g`, a program which ends by itself (its engine stopped first), a preloaded
 * library (PHP-FPM), and nothing of it on the network : a program which has no function of the network does all of it.
 *
 *     AM_TEST_LIBRARY_PROJECT=/path/to/api_maker AM_ENGINE_LIBRARY=/path/to/libam_engine.dylib vendor/bin/phpunit
 *
 * The project's migrations made public.notes (id, text, created_at ; readable by anyone ; in the publication of
 * Realtime), as crates/am-library/tests/live.rs says.
 */
final class LibraryTest extends TestCase
{
    /** Every function of PHP which reaches the network : a program without them reaches nothing. */
    private const NETWORK = 'curl_exec,curl_multi_exec,fsockopen,pfsockopen,stream_socket_client,socket_connect,socket_create,get_headers,gethostbyname';

    /** @var list<string> */
    private array $made = [];

    protected function tearDown(): void
    {
        foreach ($this->made as $made) {
            exec('rm -rf ' . escapeshellarg($made));
        }
    }

    public function testTheHeadOfARequestAndAnAnswerAreWrittenAsTheLibraryWritesThem(): void
    {
        $head = EngineLibrary::head('POST', '/rest/v1/notes?select=*', [['apikey', 'k']]);
        self::assertSame(pack('V', 4) . 'POST' . pack('V', 23) . '/rest/v1/notes?select=*' . pack('V', 1) . pack('V', 6) . 'apikey' . pack('V', 1) . 'k', $head);
        $answer = EngineLibrary::answer(pack('vvV', 200, 0, 2) . pack('V', 12) . 'content-type' . pack('V', 4) . 'text' . pack('V', 3) . 'x-a' . pack('V', 1) . '1' . 'hello');
        self::assertSame([200, null, 'hello', 'text', '1', null], [$answer->status, $answer->stream, $answer->body, $answer->header('Content-Type'), $answer->header('x-a'), $answer->header('x-b')]);
        self::assertSame(['content-type' => ['text'], 'x-a' => ['1']], $answer->headerLines());
        $streamed = EngineLibrary::answer(pack('vvV', 200, EngineLibrary::STREAMED, 0) . pack('P', 77) . 'first');
        self::assertSame([77, 'first'], [$streamed->stream, $streamed->body]);
        $this->expectException(RuntimeException::class);
        EngineLibrary::answer('short');
    }

    /** @return array{string, string} The project and the library of the live tests ; skipped without them. */
    private static function live(): array
    {
        $project = getenv('AM_TEST_LIBRARY_PROJECT');
        $library = getenv('AM_ENGINE_LIBRARY');
        if (!is_string($project) || $project === '' || !is_string($library) || $library === '') {
            self::markTestSkipped('AM_TEST_LIBRARY_PROJECT and AM_ENGINE_LIBRARY name no project and library');
        }
        return [(string) realpath($project), $library];
    }

    /**
     * Runs a program of PHP in a process of its own, without the functions of the network : its standard output, its
     * errors, its code.
     *
     * @param list<string> $settings more settings of PHP (-d)
     * @return array{string, string, int}
     */
    private function program(string $code, array $settings = []): array
    {
        $folder = sys_get_temp_dir() . '/am-php-library-' . bin2hex(random_bytes(6));
        mkdir($folder);
        $this->made[] = $folder;
        file_put_contents("$folder/app.php", "<?php\ndeclare(strict_types=1);\nrequire " . var_export(dirname(__DIR__) . '/vendor/autoload.php', true) . ";\n$code\n");
        $command = [PHP_BINARY, '-n', '-d', 'extension_dir=' . ini_get('extension_dir'), '-d', 'disable_functions=' . self::NETWORK, '-d', 'ffi.enable=1'];
        foreach (array_merge(self::extensions(), $settings) as $setting) {
            array_push($command, '-d', $setting);
        }
        $command[] = "$folder/app.php";
        $process = proc_open($command, [1 => ['pipe', 'w'], 2 => ['pipe', 'w']], $pipes, $folder, null);
        self::assertIsResource($process);
        $out = (string) stream_get_contents($pipes[1]);
        $errors = (string) stream_get_contents($pipes[2]);
        fclose($pipes[1]);
        fclose($pipes[2]);
        return [$out, $errors, proc_close($process)];
    }

    /** @return list<string> The extensions this PHP loads from its folder of extensions (-n leaves them out). */
    private static function extensions(): array
    {
        $loaded = [];
        $folder = (string) ini_get('extension_dir');
        foreach (['ffi', 'json', 'curl', 'opcache'] as $name) {
            $file = $folder . DIRECTORY_SEPARATOR . $name . (PHP_OS_FAMILY === 'Windows' ? '.dll' : '.so');
            if (is_file($file)) {
                $loaded[] = ($name === 'opcache' ? 'zend_extension=' : 'extension=') . $file;
            }
        }
        return $loaded;
    }

    public function testTheEngineOfAProjectInThisProcess(): void
    {
        [$project, $library] = self::live();
        $engine = Engine::open($project, ['library' => $library]);
        self::assertSame($engine, Engine::open($project, ['library' => $library]));
        try {
            Engine::open($project, ['library' => $library, 'listen' => true]);
            self::fail('an engine opened another way is refused');
        } catch (RuntimeException $refused) {
            self::assertStringContainsString('open it the same way', $refused->getMessage());
        }
        self::assertTrue($engine->wait(300));
        self::assertMatchesRegularExpression('/^[0-9a-f]{16}$/', $engine->build());
        $described = $engine->description();
        self::assertFalse($described['listen']);
        self::assertArrayNotHasKey('panel', $described);
        $service = (string) $described['keys']['service_role'];
        $anon = (string) $described['keys']['anon'];
        $json = ['content-type' => 'application/json'];

        // REST
        $text = 'from php ' . getmypid() . ' ' . hrtime(true);
        $inserted = $engine->request('POST', '/rest/v1/notes', ['apikey' => $service, 'authorization' => "Bearer $service", 'prefer' => 'return=representation'] + $json, json_encode(['text' => $text]));
        self::assertSame(201, $inserted->status, $inserted->body);
        $id = $inserted->json()[0]['id'];
        $read = $engine->request('GET', "/rest/v1/notes?select=text&id=eq.$id", ['apikey' => $anon]);
        self::assertSame([['text' => $text]], $read->json());
        // Without a key a local project answers as anybody (anon), as a local Supabase does ; a wrong key is refused.
        self::assertSame(200, $engine->request('GET', '/rest/v1/notes?select=text&limit=1')->status);
        self::assertSame(401, $engine->request('GET', '/rest/v1/notes', ['apikey' => 'not-a-key'])->status);
        self::assertSame(404, $engine->request('GET', '/rest/v1/no_such_table', ['apikey' => $service])->status);

        // Storage : a file larger than one piece comes back whole.
        $bucket = 'php-library-' . getmypid();
        $admin = ['authorization' => "Bearer $service"];
        self::assertSame(200, $engine->request('POST', '/storage/v1/bucket', $admin + $json, json_encode(['name' => $bucket]))->status);
        $file = random_bytes(3 * 1024 * 1024);
        $up = $engine->request('POST', "/storage/v1/object/$bucket/big.bin", $admin + ['content-type' => 'application/octet-stream'], $file);
        self::assertSame(200, $up->status, $up->body);
        $down = $engine->request('GET', "/storage/v1/object/$bucket/big.bin", $admin);
        self::assertSame(200, $down->status);
        self::assertSame(md5($file), md5($engine->body($down)));
        $engine->request('DELETE', "/storage/v1/object/$bucket", $admin + $json, json_encode(['prefixes' => ['big.bin']]));
        self::assertSame(200, $engine->request('DELETE', "/storage/v1/bucket/$bucket", $admin)->status);

        // Auth : a user made by the admin signs in with a password.
        $email = 'php-' . getmypid() . '-' . bin2hex(random_bytes(3)) . '@example.com';
        $made = $engine->request('POST', '/auth/v1/admin/users', ['apikey' => $service] + $admin + $json, json_encode(['email' => $email, 'password' => 'a-good-password-1', 'email_confirm' => true]));
        self::assertSame(200, $made->status, $made->body);
        $signed = $engine->request('POST', '/auth/v1/token?grant_type=password', ['apikey' => $anon] + $json, json_encode(['email' => $email, 'password' => 'a-good-password-1']));
        self::assertSame(200, $signed->status, $signed->body);
        self::assertNotEmpty($signed->json()['access_token']);
        self::assertSame(200, $engine->request('DELETE', '/auth/v1/admin/users/' . $made->json()['id'], ['apikey' => $service] + $admin)->status);

        // Realtime : a change of the table reaches the socket. A heartbeat is answered each time : nothing waits forever.
        $socket = $engine->socket("/realtime/v1/websocket?apikey=$service&vsn=1.0.0");
        self::assertSame(101, $socket->status, $socket->body);
        $stream = (int) $socket->stream;
        self::assertTrue($engine->send($stream, json_encode(['topic' => 'realtime:notes', 'event' => 'phx_join', 'ref' => '1', 'join_ref' => '1', 'payload' => ['config' => ['postgres_changes' => [['event' => 'INSERT', 'schema' => 'public', 'table' => 'notes']]], 'access_token' => $service]])));
        $heard = null;
        for ($tries = 0; $tries < 140 && $heard === null; $tries++) {
            $engine->request('POST', '/rest/v1/notes', ['apikey' => $service] + $json, json_encode(['text' => "php realtime $tries"]));
            usleep(500_000);
            $beat = "beat-$tries";
            self::assertTrue($engine->send($stream, json_encode(['topic' => 'phoenix', 'event' => 'heartbeat', 'payload' => new stdClass(), 'ref' => $beat])));
            while (true) {
                [$kind, $message] = $engine->next($stream);
                self::assertSame(EngineLibrary::DATA, $kind, $message);
                $said = json_decode($message, true);
                if (($said['event'] ?? '') === 'postgres_changes') {
                    $heard = $said;
                }
                if (($said['ref'] ?? '') === $beat) {
                    break;
                }
            }
        }
        self::assertNotNull($heard, 'no change reached the socket');
        self::assertStringStartsWith('php realtime', $heard['payload']['data']['record']['text']);
        $engine->drop($stream);
        self::assertFalse($engine->send($stream, 'closed'));
        self::assertSame([EngineLibrary::END, ''], $engine->next($stream));

        // Many requests, one after the other.
        $started = hrtime(true);
        for ($i = 0; $i < 200; $i++) {
            self::assertSame(200, $engine->request('GET', '/rest/v1/notes?select=id&limit=1', ['apikey' => $service])->status);
        }
        fwrite(STDERR, sprintf("\n200 requests to the engine in this process : %.1f ms\n", (hrtime(true) - $started) / 1e6));
        $engine->request('DELETE', "/rest/v1/notes?id=eq.$id", ['apikey' => $service]);

        // $g : the same engine, its calls made by the library.
        $g = G::create(['project' => $project, 'engine' => 'local', 'env' => ['AM_ENGINE_LIBRARY' => $library]]);
        $rows = $g->sys->db->gen->getAllGen(new GetAll('supabase', 'postgres', 'public.notes'));
        self::assertNotEmpty($rows);
        $streamed = 0;
        $g->sys->db->gen->getAllByStreamGen(new GetAll('supabase', 'postgres', 'public.notes'), function () use (&$streamed): void {
            $streamed++;
        });
        self::assertSame(count($rows), $streamed);
        $taken = 0;
        try {
            $g->sys->db->gen->getAllByStreamGen(new GetAll('supabase', 'postgres', 'public.notes'), function () use (&$taken): void {
                if (++$taken === 1) {
                    throw new LogicException('enough');
                }
            });
            self::fail('what the function throws ends the call');
        } catch (LogicException) {
            self::assertSame(1, $taken);
        }
        try {
            $g->sys->db->gen->getAllGen(new GetAll('supabase', 'postgres', 'public.no_such_table'));
            self::fail('a table which is not there is an error');
        } catch (AmErrors $refused) {
            self::assertGreaterThanOrEqual(400, $refused->getCode());
        }
        self::assertSame(['api' => '', 'attached' => true, 'inProcess' => true], $g->engine());
        $started = hrtime(true);
        for ($i = 0; $i < 200; $i++) {
            $g->sys->cache->getKey('am-php-library');
        }
        fwrite(STDERR, sprintf("200 calls of g in this process : %.1f ms\n", (hrtime(true) - $started) / 1e6));
    }

    public function testAProgramWithoutTheNetworkRunsItsEngineAndEndsByItselfItsEngineStoppedFirst(): void
    {
        [$project, $library] = self::live();
        [$out, $errors, $code] = $this->program(sprintf(<<<'PHP'
            $engine = \ApiMaker\Engine::open(%s, ['library' => %s, 'log' => 'stderr']);
            $key = $engine->description()['keys']['service_role'];
            echo $engine->request('GET', '/rest/v1/notes?select=id&limit=1', ['apikey' => $key])->status, "\n";
            $g = \ApiMaker\G::create(['project' => %1$s, 'env' => ['AM_ENGINE_LIBRARY' => %2$s]]);
            echo count($g->sys->db->gen->getAllGen(new \ApiMaker\Am\GetAll('supabase', 'postgres', 'public.notes'))) > 0 ? "rows\n" : "none\n";
            echo json_encode($g->engine()), "\n";
            echo function_exists('curl_exec') || function_exists('stream_socket_client') ? "network\n" : "no network\n";
            PHP, var_export($project, true), var_export($library, true)));
        self::assertSame(0, $code, $errors);
        self::assertSame("200\nrows\n" . '{"api":"","attached":true,"inProcess":true}' . "\nno network\n", $out, $errors);
        self::assertStringContainsString('Server stopped', $errors, 'the program closed its engine as it ended');
    }

    public function testAPreloadedLibraryIsTheOneOfEveryRequest(): void
    {
        [$project, $library] = self::live();
        $folder = sys_get_temp_dir() . '/am-php-preload-' . bin2hex(random_bytes(6));
        mkdir($folder);
        $this->made[] = $folder;
        file_put_contents("$folder/preload.php", "<?php\nrequire " . var_export(dirname(__DIR__) . '/vendor/autoload.php', true) . ";\n\\ApiMaker\\Engine::preload(" . var_export($library, true) . ");\n");
        // FFI is allowed only in preloaded files, as in a server of workers : a request loads nothing itself.
        [$out, $errors, $code] = $this->program(sprintf(<<<'PHP'
            $engine = \ApiMaker\Engine::open(%s, ['library' => '/nowhere/of/the/library']);
            echo $engine->request('GET', '/rest/v1/notes?select=id&limit=1', ['apikey' => $engine->description()['keys']['service_role']])->status, "\n";
            echo \ApiMaker\EngineLibrary::load(static fn (): string => '/nowhere/of/the/library')->path, "\n";
            PHP, var_export($project, true)), ['opcache.enable_cli=1', 'opcache.preload=' . "$folder/preload.php", 'ffi.enable=preload']);
        if (str_contains($errors, 'opcache') && $code !== 0) {
            self::markTestSkipped('this PHP preloads nothing : ' . trim($errors));
        }
        self::assertSame(0, $code, $errors);
        self::assertSame("200\npreloaded\n", $out, $errors);
    }

    public function testAFolderWhichIsNoProjectSaysWhy(): void
    {
        [, $library] = self::live();
        $folder = sys_get_temp_dir() . '/am-php-none-' . bin2hex(random_bytes(6));
        mkdir($folder);
        $this->made[] = $folder;
        try {
            Engine::open($folder, ['library' => $library]);
            self::fail('a folder without config.toml is refused');
        } catch (RuntimeException $refused) {
            self::assertStringContainsString('config.toml', $refused->getMessage());
        }
    }

    public function testTheHandlerOfGuzzle(): void
    {
        [$project, $library] = self::live();
        if (!class_exists(\GuzzleHttp\Client::class)) {
            self::markTestSkipped('guzzlehttp/guzzle is not installed : composer require --dev guzzlehttp/guzzle');
        }
        $engine = Engine::open($project, ['library' => $library]);
        $service = (string) $engine->description()['keys']['service_role'];
        $http = new \GuzzleHttp\Client([
            'handler' => \GuzzleHttp\HandlerStack::create($engine->guzzleHandler()),
            'base_uri' => 'http://127.0.0.1:54321',
            'headers' => ['apikey' => $service, 'authorization' => "Bearer $service"],
        ]);
        $made = $http->post('/rest/v1/notes', ['json' => ['text' => 'from guzzle'], 'headers' => ['prefer' => 'return=representation']]);
        self::assertSame(201, $made->getStatusCode());
        $id = json_decode((string) $made->getBody(), true)[0]['id'];
        self::assertSame('from guzzle', json_decode((string) $http->get("/rest/v1/notes?select=text&id=eq.$id")->getBody(), true)[0]['text']);
        try {
            $http->get('/rest/v1/no_such_table');
            self::fail('an answer of 404 throws, as Guzzle does');
        } catch (\GuzzleHttp\Exception\ClientException $refused) {
            self::assertSame(404, $refused->getResponse()->getStatusCode());
        }
        $bucket = 'php-guzzle-' . getmypid();
        $http->post('/storage/v1/bucket', ['json' => ['name' => $bucket]]);
        $file = random_bytes(2 * 1024 * 1024);
        $http->post("/storage/v1/object/$bucket/a.bin", ['body' => $file, 'headers' => ['content-type' => 'application/octet-stream']]);
        $streamed = $http->get("/storage/v1/object/$bucket/a.bin", ['stream' => true]);
        $read = '';
        while (!$streamed->getBody()->eof()) {
            $read .= $streamed->getBody()->read(65536);
        }
        self::assertSame(md5($file), md5($read));
        $sink = sys_get_temp_dir() . '/am-php-sink-' . bin2hex(random_bytes(4));
        $this->made[] = $sink;
        $http->get("/storage/v1/object/$bucket/a.bin", ['sink' => $sink]);
        self::assertSame(md5($file), md5_file($sink));
        $answers = \GuzzleHttp\Promise\Utils::unwrap(array_map(static fn (int $i) => $http->getAsync('/rest/v1/notes?select=id&limit=1'), range(1, 20)));
        self::assertCount(20, $answers);
        $http->delete("/storage/v1/object/$bucket", ['json' => ['prefixes' => ['a.bin']]]);
        $http->delete("/storage/v1/bucket/$bucket");
        $http->delete("/rest/v1/notes?id=eq.$id");
    }
}
