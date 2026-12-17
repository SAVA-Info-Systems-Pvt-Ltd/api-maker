<?php

declare(strict_types=1);

namespace ApiMaker;

/**
 * What the engine in this process answered a request, a call of `g.sys` or a socket : as its port answers it. A body
 * which comes in pieces (a large file, the rows of a stream, the messages of a socket) has a stream : Engine::next takes
 * its pieces, Engine::body all of them.
 */
final class EngineAnswer
{
    /**
     * @param list<array{string, string}> $headers the headers, their names in small letters, in their order
     * @param ?int $stream the stream of the body's pieces, when it comes in pieces
     */
    public function __construct(
        public readonly int $status,
        public readonly array $headers,
        public readonly ?int $stream,
        public readonly string $body,
    ) {
    }

    /** The first value of a header, its name in any case ; null when the answer has none. */
    public function header(string $name): ?string
    {
        $name = strtolower($name);
        foreach ($this->headers as [$named, $value]) {
            if ($named === $name) {
                return $value;
            }
        }
        return null;
    }

    /** @return array<string, list<string>> The headers by name, as a response of PSR-7 holds them. */
    public function headerLines(): array
    {
        $lines = [];
        foreach ($this->headers as [$name, $value]) {
            $lines[$name][] = $value;
        }
        return $lines;
    }

    /** The body as JSON reads it : objects as arrays. */
    public function json(): mixed
    {
        return json_decode($this->body, true, 512, JSON_THROW_ON_ERROR);
    }
}
