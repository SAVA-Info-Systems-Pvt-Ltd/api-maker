<?php

declare(strict_types=1);

namespace ApiMaker;

use ApiMaker\Am\AmErrors;
use ApiMaker\Am\AmLink;
use ApiMaker\Am\AmLogger;
use ApiMaker\Am\AmObject;
use ApiMaker\Am\AmSys;
use DateTimeImmutable;
use DateTimeInterface;
use DateTimeZone;
use JsonSerializable;
use RuntimeException;
use Throwable;

use function ApiMaker\Am\am_decode;

require_once __DIR__ . '/Am/am.php';
require_once __DIR__ . '/Am/typed.php';

/**
 * `$g` in the app : `$g->sys` of the code of API Maker (custom APIs, hooks, schedulers), called from the app's own
 * process. The same calls and the same answers as in a custom API, each with named arguments of PHP.
 *
 *     $g = \ApiMaker\G::create();
 *     $notes = $g->sys->db->gen->getAllGen('supabase', 'postgres', 'public.notes', limit: 10);
 *     $notes[0]->text;
 *
 * Each call is made by the engine for the project's account, as its code makes it, so `$g` belongs to code which
 * runs on a server. Nothing is reached until the first call, which finds the engine : with a local URL, or none, the
 * engine of ./api_maker runs inside this process (Engine::open) and each call is a call of its library, never HTTP,
 * with no key ; `url` and `key` (or SUPABASE_URL, and SUPABASE_SECRET_KEY or SUPABASE_SERVICE_ROLE_KEY) name an engine
 * of another machine, reached over HTTP (`POST <engine>/am/v1/sys/<call>`, the arguments as a list of JSON :
 * clients/spec/README.md). A call which fails throws `\ApiMaker\Am\AmErrors`. `ApiMaker\Am` holds the calls with their
 * types, written from `types.ts`, in a namespace of its own (clients/g_library.py checks them).
 */
final class G
{
    /** The calls of the code of API Maker : `$g->sys->db` (and `$g->sys->db->gen`), `$g->sys->system`, `$g->sys->cache`. */
    public readonly AmSys $sys;

    /** Lines on the standard output, under the names of the logger of the code of API Maker. */
    public readonly AmLogger $logger;

    private readonly GWire $wire;

    /**
     * @param array{url?: string, key?: string, engine?: 'auto'|'local'|'remote'|'off', project?: string, cwd?: string, headers?: array<string, string>, env?: array<string, ?string>, listen?: bool} $options
     */
    private function __construct(array $options)
    {
        $this->wire = new GWire($options);
        $this->sys = new AmSys($this->wire);
        $this->logger = new AmLogger(static function (array $parts): void {
            $written = [];
            foreach ($parts as $part) {
                $written[] = is_array($part) || is_object($part)
                    ? json_encode(GWire::plain($part), JSON_PRETTY_PRINT | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES)
                    : (is_bool($part) ? ($part ? 'true' : 'false') : (string) $part);
            }
            echo implode(' ', $written), PHP_EOL;
        });
    }

    /**
     * `$g` for the app : nothing is reached until the first call.
     *
     * @param array{url?: string, key?: string, engine?: 'auto'|'local'|'remote'|'off', project?: string, cwd?: string, headers?: array<string, string>, env?: array<string, ?string>, listen?: bool} $options
     *   `url` : the engine's URL (default SUPABASE_URL ; a local one, or none, runs the engine of the api_maker folder
     *   inside this process). `key` : the secret key of an engine reached by its URL (default SUPABASE_SECRET_KEY, else
     *   SUPABASE_SERVICE_ROLE_KEY). `engine` : auto, local, remote or off. `project` : the api_maker folder. `cwd` : the
     *   folder it is read from. `headers` : sent with every call to an engine of another machine. `env` : variables read
     *   before the environment's. `listen` : the engine in this process opens the ports of the project too.
     */
    public static function create(array $options = []): self
    {
        return new self($options);
    }

    /**
     * The engine the calls go to, found at the first call : `inProcess` when it is the engine of the folder inside this
     * process (`api` is empty then).
     *
     * @return array{api: string, attached: bool, inProcess: bool}
     */
    public function engine(): array
    {
        $found = $this->wire->engine();
        return ['api' => $found['api'], 'attached' => $found['attached'], 'inProcess' => $found['here'] !== null];
    }
}

/** The calls of one `$g` : the engine found at the first call. @internal */
final class GWire implements AmLink
{
    private const PATH = '/am/v1/sys/';

    /** @var array{api: string, key: string, attached: bool, here: ?Engine}|null */
    private ?array $found = null;

    private ?\CurlHandle $curl = null;

    /** @param array<string, mixed> $options */
    public function __construct(private readonly array $options)
    {
    }

    private static function failure(int $code, string $message): AmErrors
    {
        return new AmErrors($message, $code);
    }

    private function variable(string $name): ?string
    {
        $env = $this->options['env'] ?? [];
        $value = array_key_exists($name, $env) ? $env[$name] : getenv($name);
        return is_string($value) && $value !== '' ? $value : null;
    }

    /** @return array{api: string, key: string, attached: bool, here: ?Engine} */
    public function engine(): array
    {
        return $this->found ??= $this->find();
    }

    /**
     * Where the calls go : the decisions of Engine::localFolder, and API_MAKER=off, which has no g.
     *
     * @return array{api: string, key: string, attached: bool, here: ?Engine}
     */
    private function find(): array
    {
        $mode = $this->options['engine'] ?? 'auto';
        if (!in_array($mode, ['auto', 'local', 'remote', 'off'], true)) {
            throw self::failure(500, "engine is \"auto\", \"local\", \"remote\" or \"off\" : not \"$mode\"");
        }
        if ($this->variable('API_MAKER') === 'off' || $mode === 'off') {
            throw self::failure(503, 'API_MAKER=off : the app runs on Supabase, which has no g. g calls the API Maker engine.');
        }
        $url = $this->options['url'] ?? $this->variable('SUPABASE_URL');
        $key = $this->options['key'] ?? $this->variable('SUPABASE_SECRET_KEY') ?? $this->variable('SUPABASE_SERVICE_ROLE_KEY');
        if ($mode === 'local' || ($mode === 'auto' && ($url === null || Engine::isLocal($url)))) {
            $cwd = $this->options['cwd'] ?? (getcwd() ?: '.');
            $folder = Engine::projectFolder($this->options['project'] ?? null, $cwd);
            if ($folder !== null) {
                try {
                    $engine = Engine::open($folder, [
                        'listen' => (bool) ($this->options['listen'] ?? false),
                        'cwd' => $cwd,
                        'variable' => fn (string $name): ?string => $this->variable($name),
                    ]);
                } catch (RuntimeException $error) {
                    throw self::failure(503, $error->getMessage());
                }
                return ['api' => '', 'key' => '', 'attached' => true, 'here' => $engine];
            }
            if ($mode === 'local') {
                throw self::failure(500, "No api_maker folder with a config.toml in $cwd : `npx api-maker init` makes one.");
            }
        }
        if ($url === null) {
            throw self::failure(500, 'No engine for g : run it next to an api_maker folder, or give url and key (or SUPABASE_URL and SUPABASE_SECRET_KEY).');
        }
        if ($key === null) {
            throw self::failure(401, "No secret key for g : give key (or SUPABASE_SECRET_KEY, SUPABASE_SERVICE_ROLE_KEY). g makes the calls of the project's code, the secret key opens them.");
        }
        return ['api' => rtrim($url, '/'), 'key' => $key, 'attached' => false, 'here' => null];
    }

    /**
     * A value as plain JSON holds it : an object of JSON as an object, a date as its text in
     * UTC, a number JSON has no text for as null.
     */
    public static function plain(mixed $value, int $depth = 0): mixed
    {
        if ($depth > 500) {
            throw new RuntimeException('The value is nested too deep to be written as JSON : does it contain itself?');
        }
        if (is_string($value) || is_int($value) || $value === null || is_bool($value)) {
            return $value;
        }
        if (is_float($value)) {
            return is_finite($value) ? $value : null;
        }
        if ($value instanceof AmObject) {
            return (object) array_map(static fn ($item) => self::plain($item, $depth + 1), $value->all());
        }
        if (is_array($value)) {
            $plain = array_map(static fn ($item) => self::plain($item, $depth + 1), $value);
            return array_is_list($value) ? $plain : (object) $plain;
        }
        if ($value instanceof DateTimeInterface) {
            return DateTimeImmutable::createFromInterface($value)->setTimezone(new DateTimeZone('UTC'))->format('Y-m-d\TH:i:s.v\Z');
        }
        if ($value instanceof JsonSerializable) {
            return self::plain($value->jsonSerialize(), $depth + 1);
        }
        if ($value instanceof \UnitEnum) {
            return $value instanceof \BackedEnum ? $value->value : $value->name;
        }
        if ($value instanceof Throwable) {
            return (object) ['message' => $value->getMessage()];
        }
        return (object) array_map(static fn ($item) => self::plain($item, $depth + 1), get_object_vars($value));
    }

    /** @param list<mixed> $args */
    private static function body(array $args): string
    {
        return json_encode(self::plain(array_values($args)), JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_PRESERVE_ZERO_FRACTION | JSON_THROW_ON_ERROR);
    }

    /**
     * Posts a call to an engine of another machine. `$each` gets each line of a stream as it comes.
     *
     * @param array{api: string, key: string, attached: bool, here: ?Engine} $engine
     * @param (callable(string): bool)|null $line
     * @return array{int, string}
     */
    private function send(array $engine, string $api, string $body, ?callable $line = null): array
    {
        $this->curl ??= curl_init();
        $curl = $this->curl;
        curl_reset($curl);
        $headers = ['content-type: application/json', 'apikey: ' . $engine['key']];
        foreach ($this->options['headers'] ?? [] as $name => $value) {
            $headers[] = "$name: $value";
        }
        $kept = '';
        $whole = '';
        $stopped = null;
        curl_setopt_array($curl, [
            CURLOPT_URL => $engine['api'] . self::PATH . $api,
            CURLOPT_POST => true,
            CURLOPT_POSTFIELDS => $body,
            CURLOPT_HTTPHEADER => $headers,
            CURLOPT_TIMEOUT => 600,
            CURLOPT_CONNECTTIMEOUT => 30,
            CURLOPT_WRITEFUNCTION => static function ($curl, string $chunk) use (&$kept, &$whole, &$stopped, $line): int {
                if ($line === null || !str_contains((string) curl_getinfo($curl, CURLINFO_CONTENT_TYPE), 'ndjson')) {
                    $whole .= $chunk;
                    return strlen($chunk);
                }
                $kept .= $chunk;
                try {
                    while (($end = strpos($kept, "\n")) !== false) {
                        $one = substr($kept, 0, $end);
                        $kept = substr($kept, $end + 1);
                        if (trim($one) !== '' && !$line($one)) {
                            return strlen($chunk);
                        }
                    }
                } catch (Throwable $thrown) {
                    // What the function threw ends the call : the transfer stops.
                    $stopped = $thrown;
                    return 0;
                }
                return strlen($chunk);
            },
        ]);
        $done = curl_exec($curl);
        if ($stopped !== null) {
            throw $stopped;
        }
        if ($done === false) {
            throw self::failure(503, "The engine at {$engine['api']} did not answer : " . curl_error($curl));
        }
        return [(int) curl_getinfo($curl, CURLINFO_RESPONSE_CODE), $whole];
    }

    /** What a whole answer gives : its value, or its errors thrown. */
    private function answer(int $status, string $text): mixed
    {
        try {
            $said = am_decode($text);
        } catch (\JsonException) {
            $said = null;
        }
        if (!$said instanceof AmObject || !is_bool($said->ok)) {
            $found = $this->engine();
            $where = $found['here'] !== null ? 'in this process' : "at {$found['api']}";
            $why = $status === 404 && $found['here'] === null
                ? "The engine $where does not answer the calls of g (HTTP 404) : it needs API Maker 4.7 or newer, in project mode."
                : "The engine $where answered $status : " . substr($text, 0, 200);
            throw self::failure($status >= 400 ? $status : 502, $why);
        }
        if (!$said->ok) {
            throw new AmErrors($said->errors ?? []);
        }
        return $said->value;
    }

    public function call(string $api, array $args): mixed
    {
        $engine = $this->engine();
        $body = self::body($args);
        if ($engine['here'] !== null) {
            $answer = $engine['here']->sys($api, $body);
            if ($answer->stream !== null) {
                $engine['here']->drop($answer->stream);
            }
            return $this->answer($answer->status, $answer->body);
        }
        [$status, $text] = $this->send($engine, $api, $body);
        return $this->answer($status, $text);
    }

    /** A call of the engine of this process which hands its rows over : its lines taken one at a time. */
    private function streamHere(Engine $engine, string $api, string $body, callable $each): void
    {
        $answer = $engine->sys($api, $body);
        if ($answer->stream === null) {
            $this->answer($answer->status, $answer->body);
            throw self::failure(502, "The engine in this process gave no rows for $api.");
        }
        $ended = false;
        try {
            while (true) {
                [$kind, $line] = $engine->next($answer->stream);
                if ($kind !== EngineLibrary::DATA) {
                    $ended = true;
                    throw self::failure(502, "The engine in this process stopped before the end of the rows of $api" . ($kind === EngineLibrary::FAILED ? " : $line" : '.'));
                }
                $said = am_decode($line);
                if (isset($said->done)) {
                    $done = $said->done;
                    if (!$done->ok) {
                        throw new AmErrors($done->errors ?? []);
                    }
                    return;
                }
                foreach ($said->rows ?? [] as $row) {
                    $each($row);
                }
            }
        } finally {
            // What the function throws ends the call : the engine stops reading the rows. Its last line ended it already.
            if (!$ended) {
                $engine->drop($answer->stream);
            }
        }
    }

    public function stream(string $api, mixed $query, callable $each): void
    {
        $engine = $this->engine();
        $body = self::body([$query]);
        if ($engine['here'] !== null) {
            $this->streamHere($engine['here'], $api, $body, $each);
            return;
        }
        $done = null;
        [$status, $text] = $this->send($engine, $api, $body, static function (string $line) use ($each, &$done): bool {
            $said = am_decode($line);
            if (isset($said->done)) {
                $done = $said->done;
                return false;
            }
            foreach ($said->rows ?? [] as $row) {
                $each($row);
            }
            return true;
        });
        if ($text !== '') {
            $this->answer($status, $text);
            return;
        }
        if ($done === null) {
            throw self::failure(502, "The engine at {$engine['api']} stopped before the end of the rows of $api.");
        }
        if (!$done->ok) {
            throw new AmErrors($done->errors ?? []);
        }
    }
}
