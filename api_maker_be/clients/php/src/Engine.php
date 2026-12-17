<?php

declare(strict_types=1);

namespace ApiMaker;

use RuntimeException;

/**
 * The engine of a project, from PHP. For a local URL (or none) the engine of the app's api_maker folder runs inside
 * the process of PHP, through the library of the engine and the extension ffi : each request is a call of a function,
 * answered on the thread which calls, never a request of HTTP. The rules are the ones of every adapter (clients/spec).
 *
 *     $engine = \ApiMaker\Engine::open(\ApiMaker\Engine::projectFolder());
 *     $answer = $engine->request('GET', '/rest/v1/notes?select=*', ['apikey' => $key]);
 *     $client = new \GuzzleHttp\Client(['handler' => \GuzzleHttp\HandlerStack::create($engine->guzzleHandler())]);
 *
 * One engine runs for each folder in a process : every open of it gives the same one. It stays between the requests
 * of a server of workers (PHP-FPM), and stops with the process ; a program of the command line closes it at its end.
 * The ports of the project (its API, its panel) open only with `listen` : a server of many workers opens none.
 */
final class Engine
{
    /** How long a close waits while the engine finishes what its requests left behind, in seconds. */
    public const STOP_PATIENCE = 5.0;

    /** @var array<string, self> The engines this request opened, by folder : each one once. */
    private static array $opened = [];

    private static bool $closesAtTheEnd = false;

    /** @var array<string, mixed>|null */
    private ?array $described = null;

    private function __construct(
        private readonly EngineLibrary $library,
        public readonly int $id,
        public readonly string $folder,
        public readonly bool $listen,
        private readonly int $pid,
    ) {
    }

    /** Whether a URL is one of this machine, where an engine next to the app answers. */
    public static function isLocal(string $url): bool
    {
        $host = parse_url($url, PHP_URL_HOST);
        if (!is_string($host)) {
            return false;
        }
        return in_array(trim($host, '[]'), ['127.0.0.1', 'localhost', '::1'], true);
    }

    /** The api_maker folder of the app : the one named, else API_MAKER_PROJECT, else ./api_maker. Null without config.toml. */
    public static function projectFolder(?string $named = null, ?string $cwd = null): ?string
    {
        $fromEnvironment = getenv('API_MAKER_PROJECT');
        $name = ($named !== null && $named !== '') ? $named : (($fromEnvironment !== false && $fromEnvironment !== '') ? $fromEnvironment : 'api_maker');
        $folder = self::isAbsolute($name) ? $name : ($cwd ?? getcwd()) . DIRECTORY_SEPARATOR . $name;
        if (!is_file($folder . DIRECTORY_SEPARATOR . 'config.toml')) {
            return null;
        }
        return realpath($folder) ?: $folder;
    }

    /** Whether a path starts at the root of the disk : /x, \x or C:\x. */
    private static function isAbsolute(string $path): bool
    {
        return str_starts_with($path, '/') || str_starts_with($path, '\\') || preg_match('~^[A-Za-z]:[\\\\/]~', $path) === 1;
    }

    /** @return list<string> How the engine's commands are run : AM_ENGINE_PATH, else api_maker_be on the PATH, else npx. */
    public static function engineCommand(): array
    {
        $named = getenv('AM_ENGINE_PATH');
        if ($named !== false && $named !== '') {
            return [$named, 'project'];
        }
        $windows = PHP_OS_FAMILY === 'Windows';
        $program = self::onPath($windows ? 'api_maker_be.exe' : 'api_maker_be');
        if ($program !== null) {
            return [$program, 'project'];
        }
        $npx = self::onPath($windows ? 'npx.cmd' : 'npx');
        if ($npx !== null) {
            return [$npx, '--no-install', 'api-maker'];
        }
        throw new \RuntimeException('The API Maker engine is not found : set AM_ENGINE_PATH to an api_maker_be program, or install the engine package (npm install ' . Names::ENGINE_PACKAGE . ').');
    }

    private static function onPath(string $name, ?string $path = null): ?string
    {
        foreach (explode(PATH_SEPARATOR, $path ?? (string) getenv('PATH')) as $folder) {
            if ($folder !== '' && is_file($folder . DIRECTORY_SEPARATOR . $name)) {
                return $folder . DIRECTORY_SEPARATOR . $name;
            }
        }
        return null;
    }

    /** @return array<string, mixed> The description an engine printed : lines may come first, the JSON object starts at the first {. */
    public static function describe(string $printed): array
    {
        $start = strpos($printed, '{');
        $end = strrpos($printed, '}');
        if ($start === false || $end === false) {
            throw new \RuntimeException('The engine did not describe itself : ' . trim($printed));
        }
        $described = json_decode(substr($printed, $start, $end - $start + 1), true);
        if (!is_array($described)) {
            throw new \RuntimeException('The description of the engine is no JSON : ' . trim($printed));
        }
        return $described;
    }

    /** @return array<string, mixed> The running engine of a folder, else one started : what its .run/engine.json says. */
    public static function attach(string $folder): array
    {
        $command = array_merge(self::engineCommand(), ['attach', '--json', '--dir=' . $folder]);
        // What the engine says on its errors goes to a file : an engine which says much there never waits for a reader.
        $errors = tempnam(sys_get_temp_dir(), 'am-attach-');
        if ($errors === false) {
            throw new \RuntimeException('The engine could not be started : no temporary file.');
        }
        try {
            $process = proc_open($command, [0 => ['pipe', 'r'], 1 => ['pipe', 'w'], 2 => ['file', $errors, 'w']], $pipes);
            if (!is_resource($process)) {
                throw new \RuntimeException('The engine could not be started.');
            }
            fclose($pipes[0]);
            $printed = stream_get_contents($pipes[1]);
            fclose($pipes[1]);
            if (proc_close($process) !== 0) {
                throw new \RuntimeException('The engine could not be attached : ' . trim((string) file_get_contents($errors)));
            }
            return self::describe((string) $printed);
        } finally {
            if (is_file($errors)) {
                unlink($errors);
            }
        }
    }

    /**
     * The api_maker folder whose engine runs in this process for a Supabase URL, when the mode and the URL say so ;
     * null when the URL is used as it is (API_MAKER=off, remote mode, a URL of another machine, no folder).
     *
     * @param array{engine?: string, project?: string, cwd?: string} $options engine : auto (default), local, remote or off
     * @param (callable(string): ?string)|null $variable how a variable of the environment is read
     */
    public static function localFolder(string $supabaseUrl, array $options = [], ?callable $variable = null): ?string
    {
        $read = $variable ?? self::variable(...);
        $mode = $read('API_MAKER') === 'off' ? 'off' : ($options['engine'] ?? 'auto');
        if ($mode === 'off' || $mode === 'remote') {
            return null;
        }
        $named = $options['project'] ?? $read('API_MAKER_PROJECT');
        $folder = self::projectFolder($named ?? 'api_maker', $options['cwd'] ?? null);
        if ($folder === null || ($mode === 'auto' && !self::isLocal($supabaseUrl))) {
            return null;
        }
        return $folder;
    }

    private static function variable(string $name): ?string
    {
        $value = getenv($name);
        return is_string($value) && $value !== '' ? $value : null;
    }

    /** The file of the library of the engine on this system. */
    public static function libraryFile(): string
    {
        return match (PHP_OS_FAMILY) {
            'Windows' => 'am_engine.dll',
            'Darwin' => 'libam_engine.dylib',
            default => 'libam_engine.so',
        };
    }

    /** This machine as npm names the packages of the engine : darwin-arm64, linux-x64, win32-x64. */
    public static function platformKey(): string
    {
        $machine = strtolower(php_uname('m'));
        $arch = match ($machine) {
            'x86_64', 'amd64' => 'x64',
            'aarch64', 'arm64' => 'arm64',
            default => $machine,
        };
        $system = match (PHP_OS_FAMILY) {
            'Windows' => 'win32',
            'Darwin' => 'darwin',
            default => strtolower(PHP_OS_FAMILY),
        };
        return "$system-$arch";
    }

    /**
     * The library of the engine : AM_ENGINE_LIBRARY, else next to AM_ENGINE_PATH, next to api_maker_be on the PATH, or
     * in the npm package of the engine for this machine (node_modules of the app's folder or a folder above it).
     *
     * @param (callable(string): ?string)|null $variable how a variable of the environment is read
     */
    public static function libraryPath(?callable $variable = null, ?string $cwd = null): string
    {
        $read = $variable ?? self::variable(...);
        $file = self::libraryFile();
        $named = $read('AM_ENGINE_LIBRARY');
        if ($named !== null) {
            if (!is_file($named)) {
                throw new RuntimeException("AM_ENGINE_LIBRARY names $named, which is not there : the file of the API Maker engine library ($file).");
            }
            return realpath($named) ?: $named;
        }
        $places = [];
        $program = $read('AM_ENGINE_PATH');
        if ($program !== null) {
            $places[] = dirname(realpath($program) ?: $program) . DIRECTORY_SEPARATOR . $file;
        }
        $found = self::onPath(PHP_OS_FAMILY === 'Windows' ? 'api_maker_be.exe' : 'api_maker_be', $read('PATH') ?? '');
        if ($found !== null) {
            $places[] = dirname(realpath($found) ?: $found) . DIRECTORY_SEPARATOR . $file;
        }
        $package = Names::ENGINE_PACKAGE . '-' . self::platformKey();
        $folder = realpath($cwd ?? (getcwd() ?: '.')) ?: ($cwd ?? '.');
        while (true) {
            $places[] = $folder . DIRECTORY_SEPARATOR . 'node_modules' . DIRECTORY_SEPARATOR . str_replace('/', DIRECTORY_SEPARATOR, $package) . DIRECTORY_SEPARATOR . $file;
            $above = dirname($folder);
            if ($above === $folder) {
                break;
            }
            $folder = $above;
        }
        foreach ($places as $place) {
            if (is_file($place)) {
                return $place;
            }
        }
        throw new RuntimeException("The API Maker engine library ($file) is not found : npm install " . Names::ENGINE_PACKAGE . " in the app's folder (or set AM_ENGINE_LIBRARY to the file of the library).");
    }

    /**
     * For the file of opcache.preload of a server of workers (PHP-FPM), where ffi.enable=preload allows FFI only
     * there : loads the library once for every worker. A worker starts its engine at its first request, never before.
     */
    public static function preload(?string $library = null): void
    {
        $path = str_replace('\\', '/', $library ?? self::libraryPath());
        if (str_contains($path, '"')) {
            throw new RuntimeException("The path of the API Maker engine library has a quote : $path");
        }
        $header = tempnam(sys_get_temp_dir(), 'am-engine-');
        if ($header === false) {
            throw new RuntimeException('The library of the engine could not be preloaded : no temporary file.');
        }
        try {
            file_put_contents($header, '#define FFI_SCOPE "' . EngineLibrary::SCOPE . "\"\n#define FFI_LIB \"$path\"\n" . EngineLibrary::HEADER);
            if (\FFI::load($header) === null) {
                throw new RuntimeException("The API Maker engine library at $path could not be preloaded.");
            }
        } finally {
            unlink($header);
        }
    }

    /**
     * The engine of a project folder, in this process : the running one when the process has it, else one which
     * starts now (its requests wait until it answers).
     *
     * @param array{listen?: bool, log?: 'file'|'stderr'|'off', env?: array<string, string>, library?: string, cwd?: string, variable?: callable(string): ?string} $options
     *   `listen` : the engine opens the ports of the project too (its API, its panel) ; one process of a machine may.
     *   `log` : where the engine writes its lines (default its project's .run/app.log). `env` : variables the engine
     *   reads before the process's. `library` : the file of the library (default : Engine::libraryPath).
     */
    public static function open(string $folder, array $options = []): self
    {
        $real = realpath($folder) ?: $folder;
        $listen = (bool) ($options['listen'] ?? false);
        $opened = self::$opened[$real] ?? null;
        if ($opened !== null && $opened->pid === getmypid()) {
            if ($opened->listen !== $listen) {
                throw new RuntimeException("The engine of $real runs in this process already, " . ($opened->listen ? 'with its ports open (listen)' : 'without its ports (no listen)') . ' : open it the same way.');
            }
            return $opened;
        }
        $library = EngineLibrary::load(static fn (): string => $options['library'] ?? self::libraryPath($options['variable'] ?? null, $options['cwd'] ?? null));
        $said = ['project' => $real, 'listen' => $listen, 'log' => $options['log'] ?? 'file'];
        if (($options['env'] ?? []) !== []) {
            $said['env'] = (object) $options['env'];
        }
        $text = json_encode($said, JSON_THROW_ON_ERROR | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE);
        $id = $library->ffi->am_engine_open($text, strlen($text), $library->out());
        if ($id === 0) {
            throw new RuntimeException($library->taken());
        }
        $engine = new self($library, $id, $real, $listen, (int) getmypid());
        self::$opened[$real] = $engine;
        // A program of the command line ends with its request : its engines stop with it, as their work ends. The
        // engine of a worker of a server stays for the worker's next requests.
        if (!self::$closesAtTheEnd && in_array(PHP_SAPI, ['cli', 'phpdbg'], true)) {
            self::$closesAtTheEnd = true;
            register_shutdown_function(static function (): void {
                self::closeAll();
            });
        }
        return $engine;
    }

    /** Closes every engine this request opened, each one waiting at most `$patience` seconds while it finishes. */
    public static function closeAll(float $patience = self::STOP_PATIENCE): void
    {
        foreach (self::$opened as $engine) {
            $engine->close($patience);
        }
        self::$opened = [];
    }

    /**
     * Waits at most `$patience` seconds until the engine answers : true once it does, false while it still starts.
     * Throws why it could not start.
     */
    public function wait(float $patience = 300.0): bool
    {
        $waited = $this->library->ffi->am_engine_wait($this->id, self::millis($patience), $this->library->out());
        if ($waited < 0) {
            throw new RuntimeException($this->library->taken());
        }
        return $waited === 1;
    }

    /** @return array<string, mixed> What the engine says of itself : its project, its keys, `api` (where it answers when it listens). */
    public function description(): array
    {
        if ($this->described === null) {
            $said = $this->library->ffi->am_engine_describe($this->id, $this->library->out());
            $text = $this->library->taken();
            if ($said !== 1) {
                throw new RuntimeException($text);
            }
            $this->described = json_decode($text, true, 512, JSON_THROW_ON_ERROR);
        }
        return $this->described;
    }

    /**
     * A request, answered as the port of the engine answers it (Supabase's REST, Storage, Auth, Functions, the APIs of
     * the project) : the target is its path and query.
     *
     * @param array<int|string, string|list<string>|array{string, string}> $headers `['apikey' => $key]`, or pairs
     */
    public function request(string $method, string $target, array $headers = [], string $body = ''): EngineAnswer
    {
        $head = EngineLibrary::head($method, $target, self::pairs($headers));
        $this->library->ffi->am_engine_fetch_wait($this->id, $head, strlen($head), $body, strlen($body), $this->library->out());
        return EngineLibrary::answer($this->library->taken());
    }

    /**
     * A call of `g.sys`, as the code of the project makes it : `$call` names it ("db.getAll"), `$args` is the list of
     * its arguments as JSON. A call which hands its rows over (…ByStream) has a stream of lines.
     */
    public function sys(string $call, string $args): EngineAnswer
    {
        $this->library->ffi->am_engine_sys_wait($this->id, $call, strlen($call), $args, strlen($args), 0, $this->library->out());
        return EngineLibrary::answer($this->library->taken());
    }

    /**
     * The next piece of a stream or of a socket : its kind (EngineLibrary::END once there is none, DATA, BINARY, or
     * FAILED with why) and its bytes.
     *
     * @return array{int, string}
     */
    public function next(int $stream): array
    {
        $this->library->ffi->am_engine_next_wait($stream, $this->library->out());
        $piece = $this->library->taken();
        return $piece === '' ? [EngineLibrary::END, ''] : [ord($piece[0]), (string) substr($piece, 1)];
    }

    /** The whole body of an answer : the pieces of its stream, when it has one, read to their end. */
    public function body(EngineAnswer $answer): string
    {
        if ($answer->stream === null) {
            return $answer->body;
        }
        $body = $answer->body;
        while (true) {
            [$kind, $bytes] = $this->next($answer->stream);
            if ($kind === EngineLibrary::END) {
                return $body;
            }
            if ($kind === EngineLibrary::FAILED) {
                throw new RuntimeException('The body of the answer failed : ' . $bytes);
            }
            $body .= $bytes;
        }
    }

    /** Lets a stream go before its end, or closes a socket. */
    public function drop(int $stream): void
    {
        $this->library->ffi->am_engine_drop($stream);
    }

    /**
     * Opens a socket of Realtime's channels (`/realtime/v1/websocket?apikey=…&vsn=1.0.0`) : 101 and its stream, whose
     * pieces are its messages (Engine::next), or why it was refused.
     *
     * @param array<int|string, string|list<string>|array{string, string}> $headers
     */
    public function socket(string $target, array $headers = []): EngineAnswer
    {
        $head = EngineLibrary::head('GET', $target, self::pairs($headers));
        $this->library->ffi->am_engine_socket_wait($this->id, $head, strlen($head), $this->library->out());
        return EngineLibrary::answer($this->library->taken());
    }

    /** Says a message on a socket : text, or bytes when `$binary`. False once it is closed. */
    public function send(int $socket, string $data, bool $binary = false): bool
    {
        return $this->library->ffi->am_engine_send($socket, $binary ? 1 : 0, $data, strlen($data)) === 1;
    }

    /** The handler of Guzzle which sends its requests to this engine : `HandlerStack::create($engine->guzzleHandler())`. */
    public function guzzleHandler(): EngineGuzzleHandler
    {
        return new EngineGuzzleHandler($this);
    }

    /** The name of the sources the library of the engine was built from. */
    public function build(): string
    {
        return $this->library->build();
    }

    /**
     * Closes this open of the engine : the engine stops, waiting at most `$patience` seconds while it finishes what its
     * requests left behind (its logs, the locks of its schedulers). A copy of the process (pcntl_fork) leaves it alone.
     */
    public function close(float $patience = self::STOP_PATIENCE): void
    {
        if ((self::$opened[$this->folder] ?? null) === $this) {
            unset(self::$opened[$this->folder]);
        }
        if ($this->pid === getmypid()) {
            $this->library->ffi->am_engine_close($this->id, self::millis($patience));
        }
    }

    private static function millis(float $seconds): int
    {
        return (int) max(0, min(4_294_967_295, round($seconds * 1000)));
    }

    /**
     * @param array<int|string, string|list<string>|array{string, string}> $headers
     * @return list<array{string, string}>
     */
    private static function pairs(array $headers): array
    {
        $pairs = [];
        foreach ($headers as $name => $value) {
            if (is_int($name)) {
                $pairs[] = [(string) $value[0], (string) $value[1]];
            } elseif (is_array($value)) {
                foreach ($value as $one) {
                    $pairs[] = [$name, (string) $one];
                }
            } else {
                $pairs[] = [$name, (string) $value];
            }
        }
        return $pairs;
    }
}
