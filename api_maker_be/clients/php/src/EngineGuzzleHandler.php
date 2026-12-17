<?php

declare(strict_types=1);

namespace ApiMaker;

use GuzzleHttp\Exception\ConnectException;
use GuzzleHttp\Exception\RequestException;
use GuzzleHttp\Promise\Create;
use GuzzleHttp\Promise\PromiseInterface;
use GuzzleHttp\Psr7\FnStream;
use GuzzleHttp\Psr7\LazyOpenStream;
use GuzzleHttp\Psr7\PumpStream;
use GuzzleHttp\Psr7\Response;
use GuzzleHttp\Psr7\Utils;
use GuzzleHttp\TransferStats;
use Psr\Http\Message\RequestInterface;
use Throwable;

/**
 * The handler of Guzzle (7) which hands its requests to the engine in this process : what Guzzle's handler of curl
 * does over HTTP, done by a call of the engine's library. A Supabase client of PHP built on Guzzle is given it :
 *
 *     $http = new \GuzzleHttp\Client(['handler' => \GuzzleHttp\HandlerStack::create($engine->guzzleHandler())]);
 *
 * The host of the URL is not used : the path and the query of each request go to the engine. The body of an answer is
 * read whole, or as it is used with the option `stream` ; `sink`, `on_headers`, `on_stats` and `delay` are honoured.
 */
final class EngineGuzzleHandler
{
    /** Headers of a network the engine in this process has not : it compresses nothing, its body has its own length. */
    private const LEFT_OUT = ['accept-encoding', 'connection', 'keep-alive', 'transfer-encoding', 'upgrade', 'host', 'content-length'];

    public function __construct(private readonly Engine $engine)
    {
    }

    /** @param array<string, mixed> $options */
    public function __invoke(RequestInterface $request, array $options): PromiseInterface
    {
        if (isset($options['delay']) && is_numeric($options['delay']) && $options['delay'] > 0) {
            usleep((int) ($options['delay'] * 1000));
        }
        $started = microtime(true);
        try {
            $uri = $request->getUri();
            $path = $uri->getPath();
            $target = ($path === '' ? '/' : $path) . ($uri->getQuery() === '' ? '' : '?' . $uri->getQuery());
            $headers = [];
            foreach ($request->getHeaders() as $name => $values) {
                if (in_array(strtolower((string) $name), self::LEFT_OUT, true)) {
                    continue;
                }
                foreach ($values as $value) {
                    $headers[] = [(string) $name, $value];
                }
            }
            $answer = $this->engine->request($request->getMethod(), $target, $headers, (string) $request->getBody());
        } catch (Throwable $error) {
            $failed = new ConnectException('The API Maker engine in this process did not answer : ' . $error->getMessage(), $request, $error);
            self::stats($options, $request, null, $started, $failed);
            return Create::rejectionFor($failed);
        }
        $engine = $this->engine;
        try {
            if ($answer->stream === null) {
                $body = Utils::streamFor($answer->body);
            } elseif (!empty($options['stream'])) {
                $body = self::pieces($engine, $answer);
            } else {
                $body = Utils::streamFor($engine->body($answer));
            }
            if (isset($options['sink'])) {
                $sink = is_string($options['sink']) ? new LazyOpenStream($options['sink'], 'w+') : Utils::streamFor($options['sink']);
                Utils::copyToStream($body, $sink);
                if ($sink->isSeekable()) {
                    $sink->rewind();
                }
                $body = $sink;
            }
            $response = new Response($answer->status, $answer->headerLines(), $body);
            if (isset($options['on_headers'])) {
                if (!is_callable($options['on_headers'])) {
                    throw new \InvalidArgumentException('on_headers must be callable');
                }
                try {
                    ($options['on_headers'])($response);
                } catch (Throwable $thrown) {
                    throw new RequestException('An error was encountered during the on_headers event', $request, $response, $thrown);
                }
            }
        } catch (Throwable $error) {
            if ($answer->stream !== null) {
                $engine->drop($answer->stream);
            }
            $failed = $error instanceof RequestException ? $error : new RequestException($error->getMessage(), $request, null, $error);
            self::stats($options, $request, null, $started, $failed);
            return Create::rejectionFor($failed);
        }
        self::stats($options, $request, $response, $started, null);
        return Create::promiseFor($response);
    }

    /** The body of a streamed answer, read as it is used ; the stream is let go when the body is closed or forgotten. */
    private static function pieces(Engine $engine, EngineAnswer $answer): FnStream
    {
        $stream = (int) $answer->stream;
        $first = $answer->body;
        $ended = false;
        $pump = new PumpStream(static function () use ($engine, $stream, &$first, &$ended): string|false {
            if ($first !== '') {
                $taken = $first;
                $first = '';
                return $taken;
            }
            if ($ended) {
                return false;
            }
            [$kind, $bytes] = $engine->next($stream);
            if ($kind === EngineLibrary::DATA || $kind === EngineLibrary::BINARY) {
                return $bytes;
            }
            $ended = true;
            if ($kind === EngineLibrary::FAILED) {
                throw new \RuntimeException('The body of the answer failed : ' . $bytes);
            }
            return false;
        });
        $closed = false;
        return FnStream::decorate($pump, [
            'close' => static function () use ($engine, $stream, $pump, &$ended, &$closed): void {
                if (!$closed) {
                    $closed = true;
                    if (!$ended) {
                        $engine->drop($stream);
                    }
                    $pump->close();
                }
            },
        ]);
    }

    /** @param array<string, mixed> $options */
    private static function stats(array $options, RequestInterface $request, ?Response $response, float $started, ?Throwable $error): void
    {
        if (isset($options['on_stats']) && is_callable($options['on_stats'])) {
            ($options['on_stats'])(new TransferStats($request, $response, microtime(true) - $started, $error));
        }
    }
}
