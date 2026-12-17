<?php

declare(strict_types=1);

namespace ApiMaker;

use FFI;
use RuntimeException;

/**
 * The library of the engine in this process, through the extension ffi of PHP : the functions of
 * crates/am-library/include/am_engine.h the client calls, each one answered on the thread which calls (the `_wait`
 * ones : PHP has no other thread for an answer to come to). Loaded once in each request ; a server of workers (PHP-FPM)
 * preloads it (Engine::preload) or allows ffi (`ffi.enable=true`). The engine it runs stays in the process between
 * requests : the library is never unloaded once an engine started.
 *
 * @internal
 */
final class EngineLibrary
{
    /** The version of the functions this client speaks (am_engine_abi). */
    public const ABI = 1;

    /** The name of the functions a preloaded header gives (Engine::preload, FFI::scope). */
    public const SCOPE = 'API_MAKER_ENGINE';

    /** The body of an answer comes in pieces, from the stream it names. */
    public const STREAMED = 1;

    /** The kinds of the pieces of a stream : no more pieces, bytes (a line of g.sys, a message of text), a message of bytes, a failure. */
    public const END = 0;
    public const DATA = 1;
    public const BINARY = 2;
    public const FAILED = 3;

    /**
     * The functions of am_engine.h the client calls. The bytes it gives are declared as char : PHP hands a string to
     * them as it is, without a copy ; the library copies what it keeps.
     */
    public const HEADER = <<<'C'
        typedef struct { uint8_t *ptr; size_t len; size_t cap; } AmBytes;
        uint32_t am_engine_abi(void);
        const char *am_engine_build(void);
        void am_engine_free(AmBytes bytes);
        uint64_t am_engine_open(const char *options, size_t len, AmBytes *error);
        int32_t am_engine_wait(uint64_t engine, uint32_t millis, AmBytes *error);
        void am_engine_close(uint64_t engine, uint32_t millis);
        int32_t am_engine_describe(uint64_t engine, AmBytes *answer);
        void am_engine_fetch_wait(uint64_t engine, const char *head, size_t head_len, const char *body, size_t body_len, AmBytes *answer);
        void am_engine_sys_wait(uint64_t engine, const char *call, size_t call_len, const char *args, size_t args_len, uint32_t flags, AmBytes *answer);
        void am_engine_socket_wait(uint64_t engine, const char *head, size_t head_len, AmBytes *answer);
        int32_t am_engine_send(uint64_t socket, uint32_t binary, const char *data, size_t len);
        void am_engine_next_wait(uint64_t stream, AmBytes *piece);
        void am_engine_drop(uint64_t stream);
        C;

    private static ?self $loaded = null;

    /** The bytes the library hands over, and where it writes them : one for every call (a request of PHP runs on one thread). */
    private readonly FFI\CData $bytes;
    private readonly FFI\CData $out;

    /** @param FFI $ffi the functions (an object of FFI : its methods are the functions of the library) */
    private function __construct(public readonly FFI $ffi, public readonly string $path)
    {
        $this->bytes = $ffi->new('AmBytes');
        $this->out = FFI::addr($this->bytes);
    }

    /** Whether this request loaded the library already. */
    public static function isLoaded(): bool
    {
        return self::$loaded !== null;
    }

    /**
     * The library : the preloaded one (Engine::preload), else the file `$path` gives, loaded now.
     *
     * @param callable(): string $path where the file of the library is : asked only when it is loaded now
     */
    public static function load(callable $path): self
    {
        if (self::$loaded !== null) {
            return self::$loaded;
        }
        if (!extension_loaded('ffi')) {
            throw new RuntimeException('The extension ffi of PHP is not loaded : the API Maker engine runs in the process of the app through it (PHP built with --with-ffi, or the package php-ffi of the system, and ffi.enable in php.ini).');
        }
        $ffi = null;
        $file = 'preloaded';
        try {
            $ffi = FFI::scope(self::SCOPE);
        } catch (FFI\Exception) {
            // Not preloaded : the library is loaded now.
        }
        if ($ffi === null) {
            $file = $path();
            try {
                $ffi = FFI::cdef(self::HEADER, $file);
            } catch (FFI\Exception $error) {
                $restricted = str_contains($error->getMessage(), 'ffi.enable');
                throw new RuntimeException($restricted
                    ? 'FFI of PHP is allowed only in preloaded files here (ffi.enable=' . ini_get('ffi.enable') . ') : call \ApiMaker\Engine::preload() in the file of opcache.preload, or set ffi.enable=true.'
                    : "The API Maker engine library at $file could not be loaded : " . $error->getMessage(), 0, $error);
            }
        }
        $abi = $ffi->am_engine_abi();
        if ($abi !== self::ABI) {
            throw new RuntimeException("The API Maker engine library at $file speaks version $abi of its functions, this client " . self::ABI . ' : update both.');
        }
        return self::$loaded = new self($ffi, $file);
    }

    /** Where the library writes the bytes of its answer. */
    public function out(): FFI\CData
    {
        return $this->out;
    }

    /** The bytes the library wrote, given back to it. */
    public function taken(): string
    {
        $bytes = $this->bytes;
        if ($bytes->ptr === null) {
            return '';
        }
        $taken = $bytes->len > 0 ? FFI::string($bytes->ptr, $bytes->len) : '';
        $this->ffi->am_engine_free($bytes);
        // Never given back twice : a call which writes nothing leaves nothing to give back.
        $bytes->ptr = null;
        $bytes->len = 0;
        $bytes->cap = 0;
        return $taken;
    }

    /** The name of the sources the library was built from. */
    public function build(): string
    {
        $build = $this->ffi->am_engine_build();
        return is_string($build) ? $build : FFI::string($build);
    }

    /**
     * The head of a request, as the library reads it : the method, the target (path and query), the headers.
     *
     * @param iterable<array{string, string}> $headers
     */
    public static function head(string $method, string $target, iterable $headers): string
    {
        $written = '';
        $count = 0;
        foreach ($headers as [$name, $value]) {
            $written .= pack('V', strlen($name)) . $name . pack('V', strlen($value)) . $value;
            $count++;
        }
        return pack('V', strlen($method)) . $method . pack('V', strlen($target)) . $target . pack('V', $count) . $written;
    }

    /** An answer as the library writes it : its status, its headers, its stream when its body comes in pieces, its body. */
    public static function answer(string $data): EngineAnswer
    {
        if (strlen($data) < 8) {
            throw new RuntimeException('The API Maker engine library wrote an answer of ' . strlen($data) . ' bytes : too short.');
        }
        ['status' => $status, 'flags' => $flags, 'count' => $count] = unpack('vstatus/vflags/Vcount', $data);
        $at = 8;
        $headers = [];
        for ($i = 0; $i < $count; $i++) {
            $length = unpack('V', $data, $at)[1];
            $name = substr($data, $at + 4, $length);
            $at += 4 + $length;
            $length = unpack('V', $data, $at)[1];
            $headers[] = [$name, substr($data, $at + 4, $length)];
            $at += 4 + $length;
        }
        $stream = null;
        if (($flags & self::STREAMED) !== 0) {
            $stream = unpack('P', $data, $at)[1];
            $at += 8;
        }
        return new EngineAnswer($status, $headers, $stream, (string) substr($data, $at));
    }
}
