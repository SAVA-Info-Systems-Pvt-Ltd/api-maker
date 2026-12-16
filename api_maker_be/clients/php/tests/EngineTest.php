<?php

declare(strict_types=1);

use ApiMaker\Engine;
use ApiMaker\Names;
use PHPUnit\Framework\TestCase;

/**
 * The decisions of every adapter (clients/spec/cases.json), against a fake engine program which says how it was called
 * and describes an engine. The cases change the environment and the current folder : each test gives both back as it
 * found them.
 */
final class EngineTest extends TestCase
{
    private const VARIABLES = ['AM_ENGINE_PATH', 'API_MAKER', 'API_MAKER_PROJECT', 'PATH'];

    /** @var array<string, string|false> */
    private array $found = [];
    private string $folder = '';
    /** @var list<string> */
    private array $made = [];

    protected function setUp(): void
    {
        foreach (self::VARIABLES as $name) {
            $this->found[$name] = getenv($name);
        }
        $this->folder = (string) getcwd();
    }

    protected function tearDown(): void
    {
        foreach ($this->found as $name => $value) {
            putenv($value === false ? $name : "$name=$value");
        }
        chdir($this->folder);
        foreach ($this->made as $made) {
            self::remove($made);
        }
    }

    private static function remove(string $path): void
    {
        if (is_dir($path) && !is_link($path)) {
            foreach (scandir($path) ?: [] as $entry) {
                if ($entry !== '.' && $entry !== '..') {
                    self::remove("$path/$entry");
                }
            }
            rmdir($path);
        } elseif (file_exists($path) || is_link($path)) {
            unlink($path);
        }
    }

    /** @return array<string, mixed> */
    private static function cases(): array
    {
        return json_decode((string) file_get_contents(__DIR__ . '/../../spec/cases.json'), true, 512, JSON_THROW_ON_ERROR);
    }

    private function root(): string
    {
        $root = sys_get_temp_dir() . '/am-php-' . bin2hex(random_bytes(6));
        mkdir($root);
        $this->made[] = $root;
        return $root;
    }

    private static function executable(string $path, string $text): string
    {
        if (!is_dir(dirname($path))) {
            mkdir(dirname($path), 0755, true);
        }
        file_put_contents($path, $text);
        chmod($path, 0755);
        return $path;
    }

    /** A fake engine in root : it writes how it was called in root/called, and prints what an engine prints. */
    private static function fakeEngine(string $root, string $printed): string
    {
        return self::executable("$root/api_maker_be", "#!/bin/sh\necho \"\$*\" > \"$root/called\"\nprintf '%s' '" . str_replace("'", "'\\''", $printed) . "'\n");
    }

    private static function called(string $root): string
    {
        return is_file("$root/called") ? trim((string) file_get_contents("$root/called")) : '';
    }

    private static function project(string $folder): void
    {
        mkdir($folder, 0755, true);
        file_put_contents("$folder/config.toml", "[project]\nname = \"demo\"\n");
    }

    public function testLocalUrlsAreTheOnesOfThisMachine(): void
    {
        $cases = self::cases();
        foreach ($cases['local'] as $url) {
            $this->assertTrue(Engine::isLocal($url), $url);
        }
        foreach ($cases['notLocal'] as $url) {
            $this->assertFalse(Engine::isLocal($url), $url);
        }
    }

    public function testADescriptionIsReadAfterWhatCameFirst(): void
    {
        $description = self::cases()['description'];
        $engine = Engine::describe($description['printed']);
        $this->assertSame($description['api'], $engine['api']);
        $this->assertSame(7, $engine['pid']);
        $this->assertSame('sb_publishable_x', $engine['keys']['publishable']);
        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessage('nothing');
        Engine::describe('nothing');
    }

    public function testEveryDecisionOfTheSpec(): void
    {
        if (PHP_OS_FAMILY === 'Windows') {
            $this->markTestSkipped('the fake engine is a shell script');
        }
        $cases = self::cases();
        $printed = $cases['description']['printed'];
        foreach ($cases['engineUrl'] as $case) {
            $name = $case['name'];
            $root = $this->root();
            $folder = $case['folder'] === true ? "$root/api_maker" : (is_string($case['folder']) ? "$root/{$case['folder']}" : null);
            if ($folder !== null) {
                self::project($folder);
            }
            $rooted = static fn (string $value): string => str_replace('<root>', $root, $value);
            putenv('AM_ENGINE_PATH=' . self::fakeEngine($root, $printed));
            putenv('API_MAKER');
            putenv('API_MAKER_PROJECT');
            foreach ($case['env'] as $variable => $value) {
                putenv("$variable=" . $rooted($value));
            }
            chdir($root);
            $got = Engine::engineUrl($case['url'], array_map($rooted, $case['options']));
            $called = self::called($root);
            if ($case['attaches']) {
                $this->assertSame($cases['description']['api'], $got, "$name : the engine's address");
                $this->assertSame('project attach --json --dir=' . realpath((string) $folder), $called, $name);
            } else {
                $this->assertSame($case['url'], $got, "$name : the URL as it is");
                $this->assertSame('', $called, "$name : nothing is started");
            }
        }
    }

    public function testTheEngineIsFoundInItsOrder(): void
    {
        if (PHP_OS_FAMILY === 'Windows') {
            $this->markTestSkipped('the names of the programs differ on Windows');
        }
        foreach (self::cases()['engineCommand'] as $case) {
            $name = $case['name'];
            $root = $this->root();
            $path = "$root/bin";
            mkdir($path);
            foreach ($case['onPath'] as $program) {
                self::executable("$path/$program", "#!/bin/sh\nexit 0\n");
            }
            $named = "$root/named/api_maker_be";
            putenv($case['named'] ? "AM_ENGINE_PATH=$named" : 'AM_ENGINE_PATH');
            putenv("PATH=$path");
            if ($case['command'] === null) {
                try {
                    Engine::engineCommand();
                    $this->fail("$name : an error");
                } catch (RuntimeException $none) {
                    $this->assertStringContainsString('engine is not found', $none->getMessage(), $name);
                    $this->assertStringContainsString('AM_ENGINE_PATH', $none->getMessage(), $name);
                    // The engine package of names.json (clients/names.py writes Names.php) : how the person adds it.
                    $this->assertStringContainsString('npm install ' . Names::ENGINE_PACKAGE, $none->getMessage(), $name);
                }
                continue;
            }
            $expected = array_map(static fn (string $part): string => str_replace(['<named>', '<path>'], [$named, $path], $part), $case['command']);
            $this->assertSame($expected, Engine::engineCommand(), $name);
        }
    }

    public function testAnEngineWhichFailsSaysWhy(): void
    {
        if (PHP_OS_FAMILY === 'Windows') {
            $this->markTestSkipped('the fake engine is a shell script');
        }
        $root = $this->root();
        $files = static fn (): array => glob(sys_get_temp_dir() . '/am-attach-*') ?: [];
        $before = $files();
        // More than a pipe holds goes to the errors first : the engine is never left waiting for its reader.
        putenv('AM_ENGINE_PATH=' . self::executable("$root/api_maker_be", "#!/bin/sh\nhead -c 200000 /dev/zero | tr '\\0' 'x' >&2\necho >&2\necho 'the port is taken' >&2\nexit 3\n"));
        try {
            Engine::attach($root);
            $this->fail('an engine which fails is an error');
        } catch (RuntimeException $failed) {
            $this->assertStringStartsWith('The engine could not be attached', $failed->getMessage());
            $this->assertStringEndsWith('the port is taken', $failed->getMessage());
        }
        $this->assertSame($before, $files(), 'the file of the errors is removed');
    }

    public function testTheFolderIsFoundFromTheOneGiven(): void
    {
        $root = $this->root();
        self::project("$root/app/api_maker");
        putenv('API_MAKER_PROJECT');
        // The folder is found from the one given, not from the current one ; a full path from nowhere else.
        $this->assertSame(realpath("$root/app/api_maker"), Engine::projectFolder(null, "$root/app"));
        $this->assertNull(Engine::projectFolder(null, $root));
        $this->assertSame(realpath("$root/app/api_maker"), Engine::projectFolder("$root/app/api_maker", '/'));
    }
}
