<?php

declare(strict_types=1);

use ApiMaker\Am\AmErrors;
use ApiMaker\G;
use PHPUnit\Framework\TestCase;

/**
 * `$g` : what a call sends and gives (plain JSON, the typed answers of `ApiMaker\Am`, `AmErrors`), streams, how the
 * engine is found, and that `ApiMaker\Am` is the runner's library. A fake engine answers here (PHP's own server,
 * tests/fake_engine.php) ; the last test runs calls on a real one, inside this process (AM_TEST_G_PROJECT,
 * AM_ENGINE_LIBRARY).
 */
final class GTest extends TestCase
{
    private const NONE = ['SUPABASE_URL' => null, 'SUPABASE_SECRET_KEY' => null, 'SUPABASE_SERVICE_ROLE_KEY' => null, 'API_MAKER' => null, 'AM_ENGINE_PATH' => null, 'AM_ENGINE_LIBRARY' => null];

    /** @var list<array{0: resource, 1: string}> */
    private array $servers = [];
    /** @var list<string> */
    private array $made = [];

    protected function tearDown(): void
    {
        foreach ($this->servers as [$server]) {
            proc_terminate($server);
            proc_close($server);
        }
        foreach ($this->made as $made) {
            exec('rm -rf ' . escapeshellarg($made));
        }
    }

    private function folder(): string
    {
        $folder = sys_get_temp_dir() . '/am-g-php-' . bin2hex(random_bytes(6));
        mkdir($folder);
        $this->made[] = $folder;
        return $folder;
    }

    /**
     * A fake engine answering as `$answers` says : its URL, and what reads the calls it was made.
     *
     * @param array<string, mixed> $answers
     * @return array{string, Closure(): list<array{call: string, args: list<mixed>, headers: array<string, string>}>}
     */
    private function fake(array $answers): array
    {
        $folder = $this->folder();
        file_put_contents("$folder/answer.json", json_encode($answers));
        $port = 0;
        $socket = stream_socket_server('tcp://127.0.0.1:0');
        $port = (int) substr((string) stream_socket_get_name($socket, false), strrpos((string) stream_socket_get_name($socket, false), ':') + 1);
        fclose($socket);
        $server = proc_open(
            [PHP_BINARY, '-S', "127.0.0.1:$port", __DIR__ . '/fake_engine.php'],
            [['pipe', 'r'], ['file', '/dev/null', 'w'], ['file', '/dev/null', 'w']],
            $pipes,
            null,
            // One process : what proc_terminate stops is the whole server (workers of PHP_CLI_SERVER_WORKERS outlive it).
            ['FAKE_LOG' => "$folder/log", 'FAKE_ANSWER' => "$folder/answer.json"],
        );
        $this->servers[] = [$server, $folder];
        for ($tries = 0; $tries < 100 && @fsockopen('127.0.0.1', $port) === false; $tries++) {
            usleep(20000);
        }
        $asked = static fn (): array => array_map(
            static fn (string $line): array => json_decode($line, true),
            file_exists("$folder/log") ? file("$folder/log", FILE_IGNORE_NEW_LINES) : [],
        );
        return ["http://127.0.0.1:$port", $asked];
    }

    private static function ok(mixed $value): array
    {
        return ['json' => ['ok' => true, 'value' => $value]];
    }

    private function remote(string $url): G
    {
        return G::create(['url' => $url, 'key' => 'sb_secret_test', 'env' => self::NONE]);
    }

    public function testNothingIsReachedBeforeTheFirstCallWhichPostsItsArguments(): void
    {
        [$url, $asked] = $this->fake(['*' => self::ok([['id' => 1, 'name' => 'pen']])]);
        $g = $this->remote($url);
        self::assertSame([], $asked());
        $rows = $g->sys->db->gen->getAllGen('supabase', 'postgres', 'public.products', limit: 2, sort: '-id');
        self::assertSame('pen', $rows[0]->name);
        $call = $asked()[0];
        self::assertSame('db.gen.getAllGen', $call['call']);
        self::assertSame([['instance' => 'supabase', 'database' => 'postgres', 'collection' => 'public.products', 'queryParams' => ['limit' => 2, 'sort' => '-id']]], $call['args']);
        self::assertSame('sb_secret_test', $call['headers']['apikey']);
        self::assertArrayNotHasKey('x-am-values', $call['headers'], 'plain JSON, the values of PHP');
        self::assertArrayNotHasKey('authorization', $call['headers']);
        $g->sys->db->gen->full->countGen('i', 'd', 'c');
        self::assertSame(['$full' => true], $asked()[1]['args'][array_key_last($asked()[1]['args'])]);
        self::assertSame(['api' => $url, 'attached' => false, 'inProcess' => false], $g->engine());
    }

    public function testACallWhichFailsThrowsItsErrors(): void
    {
        [$url] = $this->fake([
            'db.getAll' => ['json' => ['ok' => false, 'errors' => [['code' => 400, 'message' => "Schema is not defined for this collection 'x'."]]]],
            '*' => ['status' => 404, 'text' => '<html>Not Found</html>'],
        ]);
        $g = $this->remote($url);
        try {
            $g->sys->db->getAll('supabase', 'postgres', 'x');
            self::fail('no error');
        } catch (AmErrors $refused) {
            self::assertSame(400, $refused->getCode());
            self::assertStringContainsString('Schema is not defined', $refused->getMessage());
        }
        try {
            $g->sys->cache->getKey('k');
            self::fail('no error');
        } catch (AmErrors $refused) {
            self::assertSame(404, $refused->getCode());
            self::assertStringContainsString('it needs API Maker 4.7 or newer', $refused->getMessage());
        }
        try {
            G::create(['url' => 'http://127.0.0.1:9', 'key' => 'k', 'env' => self::NONE])->sys->cache->getKey('k');
            self::fail('no error');
        } catch (AmErrors $refused) {
            self::assertSame(503, $refused->getCode());
            self::assertStringContainsString('did not answer', $refused->getMessage());
        }
    }

    /** @return array{string, Closure(): list<array<string, mixed>>} */
    private function streamFake(): array
    {
        $many = array_map(static fn (int $id): string => json_encode(['rows' => [['id' => $id]]]), range(0, 99));
        return $this->fake([
            'rows' => ['lines' => ['{"rows":[{"id":1},{"id":2}]}', '{"to":3,"rows":[{"id":3}]}', '{"done":{"ok":true,"value":null}}']],
            'refused' => ['json' => ['ok' => false, 'errors' => [['code' => 404, 'message' => 'No table']]]],
            'broke' => ['lines' => ['{"rows":[{"id":1}]}', '{"done":{"ok":false,"errors":[{"code":500,"message":"The connection broke"}]}}']],
            'many' => ['lines' => [...$many, '{"done":{"ok":true}}']],
            '*' => ['lines' => ['{"rows":[{"id":1}]}']],
        ]);
    }

    public function testTheRowsOfAStreamReachTheFunctionOneByOne(): void
    {
        [$url, $asked] = $this->streamFake();
        $g = $this->remote($url);
        $seen = [];
        $g->sys->db->gen->queryByStreamGen(['instance' => 'i', 'case' => 'rows'], function ($row) use (&$seen): void {
            $seen[] = $row->id;
        });
        self::assertSame([1, 2, 3], $seen);
        self::assertSame('db.gen.queryByStreamGen', $asked()[0]['call']);
        self::assertCount(1, $asked()[0]['args'], 'the function stays here');
    }

    public function testAStreamWhichFailsThrowsItsErrorsAndWhatTheFunctionThrowsEndsIt(): void
    {
        [$url] = $this->streamFake();
        $g = $this->remote($url);
        try {
            $g->sys->db->getAllByStream(['case' => 'refused'], static function (): void {
            });
            self::fail('no error');
        } catch (AmErrors $refused) {
            self::assertSame('No table', $refused->getMessage());
        }
        $seen = 0;
        try {
            $g->sys->db->queryByStream(['case' => 'broke'], function () use (&$seen): void {
                $seen++;
            });
            self::fail('no error');
        } catch (AmErrors $refused) {
            self::assertSame(['The connection broke', 1], [$refused->getMessage(), $seen]);
        }
        try {
            $g->sys->db->getAllByStream(['case' => 'cut'], static function (): void {
            });
            self::fail('no error');
        } catch (AmErrors $refused) {
            self::assertStringContainsString('stopped before the end of the rows', $refused->getMessage());
        }
        $taken = 0;
        try {
            $g->sys->db->gen->getAllByStreamGen(['case' => 'many'], function ($row) use (&$taken): void {
                $taken++;
                if ($row->id === 2) {
                    throw new LogicException('enough');
                }
            });
            self::fail('no error');
        } catch (LogicException $thrown) {
            self::assertSame(['enough', 3], [$thrown->getMessage(), $taken]);
        }
    }

    /** An app with an api_maker folder. */
    private function app(): string
    {
        $root = $this->folder();
        mkdir("$root/api_maker");
        file_put_contents("$root/api_maker/config.toml", "[project]\nname = \"demo\"\n");
        return $root;
    }

    public function testTheEngineOfTheFolderRunsInThisProcessWithoutItsLibraryTheCallSaysWhereItLooks(): void
    {
        if (\ApiMaker\EngineLibrary::isLoaded()) {
            self::markTestSkipped('the library of the engine is loaded in this process already : it is loaded once');
        }
        $root = $this->app();
        $nowhere = "$root/nowhere/" . \ApiMaker\Engine::libraryFile();
        foreach ([['AM_ENGINE_LIBRARY' => $nowhere] + self::NONE, ['AM_ENGINE_LIBRARY' => $nowhere, 'SUPABASE_URL' => 'http://localhost:54321', 'SUPABASE_SECRET_KEY' => 'sb_secret_env'] + self::NONE] as $env) {
            try {
                G::create(['cwd' => $root, 'env' => $env])->sys->cache->getKey('k');
                self::fail('a library which is not there is an error');
            } catch (AmErrors $refused) {
                self::assertSame(503, $refused->getCode());
                self::assertStringContainsString("AM_ENGINE_LIBRARY names $nowhere", $refused->getMessage());
            }
        }
    }

    public function testAUrlOfAnotherMachineAndRemoteModeGoOverHttpWithTheSecretKey(): void
    {
        [$url, $asked] = $this->fake(['*' => self::ok('2')]);
        $root = $this->app();
        $env = ['AM_ENGINE_LIBRARY' => "$root/nowhere/library", 'SUPABASE_URL' => 'http://localhost:54321', 'SUPABASE_SECRET_KEY' => 'sb_secret_env'] + self::NONE;
        $remote = G::create(['cwd' => $root, 'env' => $env, 'url' => $url, 'engine' => 'remote']);
        self::assertSame('2', $remote->sys->cache->getKey('k'));
        self::assertSame('sb_secret_env', $asked()[0]['headers']['apikey']);
        self::assertSame(['api' => $url, 'attached' => false, 'inProcess' => false], $remote->engine());
        G::create(['cwd' => $this->folder(), 'env' => ['SUPABASE_URL' => $url, 'SUPABASE_SERVICE_ROLE_KEY' => 'eyJ.role'] + self::NONE])->sys->cache->getKey('k');
        self::assertSame('eyJ.role', $asked()[1]['headers']['apikey'], 'no folder : the URL, with the legacy key');
    }

    public function testNoEngineNoKeyOrApiMakerOffSayWhatToDo(): void
    {
        $empty = $this->folder();
        $cases = [
            [['cwd' => $empty, 'env' => self::NONE], 'No engine for g'],
            [['cwd' => $empty, 'env' => self::NONE, 'engine' => 'local'], 'No api_maker folder'],
            [['url' => 'https://api.example.com', 'env' => self::NONE], 'No secret key'],
            [['engine' => 'cloud', 'env' => self::NONE], 'not "cloud"'],
            [['url' => 'http://127.0.0.1:9', 'key' => 'k', 'env' => ['API_MAKER' => 'off'] + self::NONE], 'API_MAKER=off'],
        ];
        foreach ($cases as [$options, $said]) {
            try {
                G::create($options)->sys->cache->getKey('k');
                self::fail("no error : $said");
            } catch (AmErrors $refused) {
                self::assertStringContainsString($said, $refused->getMessage());
            }
        }
    }

    public function testTheLibraryOfGMakesTheCallsOfTheRunnerInItsOwnNamespace(): void
    {
        // Every call of $g->sys of the runner of JavaScript, and no other (clients/g_library.py).
        exec('python3 ' . escapeshellarg(__DIR__ . '/../../g_library.py') . ' check 2>&1', $said, $status);
        self::assertSame(0, $status, implode("\n", $said));
        foreach (['am.php', 'typed.php'] as $name) {
            $copied = (string) file_get_contents(__DIR__ . "/../src/Am/$name");
            self::assertStringContainsString("declare(strict_types=1);\n\nnamespace ApiMaker\\Am;", $copied);
        }
        self::assertFalse(class_exists('Cache', false) || class_exists('GetAll', false), 'no class of the library is a global one');
        self::assertTrue(class_exists(\ApiMaker\Am\GetAll::class));
    }

    public function testLiveCallsOfARealEngine(): void
    {
        $project = getenv('AM_TEST_G_PROJECT');
        if (!is_string($project) || $project === '') {
            self::markTestSkipped('AM_TEST_G_PROJECT names no api_maker folder');
        }
        $g = G::create(['project' => $project, 'engine' => 'local']);
        $table = 'public.am_g_live_php';
        $sql = static fn (string $text) => $g->sys->system->executeQuery('supabase', ['text' => $text, 'values' => []], database: 'postgres');
        $sql("drop table if exists $table");
        $sql("create table $table (id bigint generated always as identity primary key, name text not null, qty integer not null default 0)");
        try {
            $saved = $g->sys->db->gen->saveSingleOrMultipleGen('supabase', 'postgres', $table, [['name' => 'pen', 'qty' => 2], ['name' => 'ink', 'qty' => 5]]);
            self::assertCount(2, $saved->rows());
            $rows = $g->sys->db->gen->getAllGen('supabase', 'postgres', $table, find: ['qty' => ['$gte' => 2]], sort: 'name');
            self::assertSame(['ink', 'pen'], array_map(static fn ($row) => $row->name, $rows));
            try {
                $g->sys->db->getAll('supabase', 'postgres', $table);
                self::fail('a table without a schema of API Maker');
            } catch (AmErrors $refused) {
                self::assertSame(400, $refused->getCode());
            }
            $sql("insert into $table (name, qty) select 'row ' || n, n from generate_series(1, 2500) n");
            $seen = 0;
            $g->sys->db->gen->getAllByStreamGen(['instance' => 'supabase', 'database' => 'postgres', 'collection' => $table], function () use (&$seen): void {
                $seen++;
            });
            self::assertSame(2502, $seen);
            $g->sys->cache->setKey('am-g-live-php', 'kept', 60);
            self::assertSame('kept', $g->sys->cache->getKey('am-g-live-php'));
            self::assertTrue($g->engine()['inProcess']);
        } finally {
            $sql("drop table if exists $table");
        }
    }
}
