<?php
/**
 * The library of `$g` in PHP : the calls of `$g->sys` with their types (`typed.php`, written from `types.ts`), the
 * values of JSON and the errors, in the namespace `ApiMaker\Am` : an app's own classes stay its own. The app gets
 * `$g` from `\ApiMaker\G::create()` : a call takes named arguments, each with its type, and what it answers has a
 * type : rows are a list of `AmObject`, a count an `int`, what an API describes a class whose keys are documented
 * properties (`$changed->updatedRowsCount`).
 */

declare(strict_types=1);

namespace ApiMaker\Am;

use ArrayAccess;
use ArrayIterator;
use BadMethodCallException;
use Closure;
use Countable;
use InvalidArgumentException;
use Iterator;
use IteratorAggregate;
use JsonSerializable;
use RuntimeException;
use stdClass;

/** The classes of this file the code of an account names : the ones which start with `Am`, as the others are found. */
const AM_CLASSES = ['AmErrors', 'AmObject', 'AmGiven', 'AmParams', 'AmSaved', 'AmBytes', 'AmLink', 'AmPart', 'AmSys', 'AmLogger', 'AmG'];

/** What says that a call is asked for its whole answer : the last of its arguments. */
const AM_FULL = ['$full' => true];

// ───────────────────────────────────────── values ─────────────────────────────────────────

/**
 * An object of JSON : `$g->req->body->id` and `$g->req['body']['id']` are the same. A key which is not there is
 * `null`, as it is `undefined` in JavaScript. A row of a table is one : its columns are its keys.
 *
 * Its keys are the code's own. It is a `stdClass` for the tools (PHPStan, Psalm, the editors) : any name is a
 * property of it there, as it is when the code runs. It keeps its keys itself : none is a property of PHP.
 *
 * @implements ArrayAccess<array-key, mixed>
 * @implements IteratorAggregate<array-key, mixed>
 */
class AmObject extends stdClass implements ArrayAccess, IteratorAggregate, Countable, JsonSerializable
{
    /**
     * Its own : a class which reads its keys (`AmGiven`) reads a key named `data` as any other, by `__get`.
     *
     * @var array<array-key, mixed>
     */
    private array $data;

    /** @param array<array-key, mixed> $data Its keys and values. */
    final public function __construct(array $data = [])
    {
        $this->data = $data;
    }

    public function &__get(string $name): mixed
    {
        if (array_key_exists($name, $this->data)) {
            return $this->data[$name];
        }
        $missing = null;
        return $missing;
    }

    public function __set(string $name, mixed $value): void
    {
        $this->data[$name] = $value;
    }

    public function __isset(string $name): bool
    {
        return isset($this->data[$name]);
    }

    public function __unset(string $name): void
    {
        unset($this->data[$name]);
    }

    public function offsetExists(mixed $offset): bool
    {
        return isset($this->data[$offset]);
    }

    public function &offsetGet(mixed $offset): mixed
    {
        if (array_key_exists($offset, $this->data)) {
            return $this->data[$offset];
        }
        $missing = null;
        return $missing;
    }

    public function offsetSet(mixed $offset, mixed $value): void
    {
        if ($offset === null) {
            $this->data[] = $value;
        } else {
            $this->data[$offset] = $value;
        }
    }

    public function offsetUnset(mixed $offset): void
    {
        unset($this->data[$offset]);
    }

    /** @return Iterator<array-key, mixed> */
    public function getIterator(): Iterator
    {
        return new ArrayIterator($this->data);
    }

    public function count(): int
    {
        return count($this->data);
    }

    public function jsonSerialize(): mixed
    {
        return (object) $this->data;
    }

    /**
     * The keys and values, as they are.
     *
     * @return array<array-key, mixed>
     */
    public function all(): array
    {
        return $this->data;
    }

    /** A value, or `$default` when the key is not there. */
    public function get(string $name, mixed $default = null): mixed
    {
        return array_key_exists($name, $this->data) ? $this->data[$name] : $default;
    }

    /**
     * The keys and values as arrays of PHP, all the way down.
     *
     * @return array<array-key, mixed>
     */
    public function toArray(): array
    {
        $convert = static function ($value) use (&$convert) {
            if ($value instanceof AmObject) {
                return array_map($convert, $value->all());
            }
            return is_array($value) ? array_map($convert, $value) : $value;
        };
        return array_map($convert, $this->data);
    }
}

/**
 * A part of the request of a run, or what an API made for the hooks which follow it, which came as a text of its own
 * and which nobody read yet. The request holds it in the place of the part until code reads the part : code never
 * gets one in its hands.
 *
 * It holds the frame its text stands in, and where : nothing is copied until somebody reads the part.
 *
 * @internal
 */
final class AmUnread
{
    private bool $read = false;

    private mixed $value = null;

    /** @param string $frame What the text stands in : `$length` bytes of it, from `$at` on. */
    public function __construct(private readonly string $frame, private readonly int $at, private readonly int $length)
    {
    }

    /** The text the part came as. */
    public function text(): string
    {
        return substr($this->frame, $this->at, $this->length);
    }

    /** Whether the part came as this very text : it is held against it where it stands. */
    public function cameAs(string $text): bool
    {
        return strlen($text) === $this->length && substr_compare($this->frame, $text, $this->at, $this->length) === 0;
    }

    /** Whether somebody read the part : through the request it came with, or through a copy of that request. */
    public function wasRead(): bool
    {
        return $this->read;
    }

    /** The part : read once, and the same value for everybody who holds this. */
    public function value(): mixed
    {
        if (!$this->read) {
            $this->value = am_decode(substr($this->frame, $this->at, $this->length));
            $this->read = true;
        }
        return $this->value;
    }
}

/**
 * The request and the answer of a run : `$g->req`, `$g->res`. A part which came as a text of its own is read the
 * first time code reads it, whichever way code reaches it (`->body`, `['body']`, `->get('body')`, a loop over the
 * request, `json_encode`, `->all()`) ; until then the object holds what stands for it (`AmUnread`). Asking whether a
 * part is there, counting the parts, putting something else in the place of a part and taking a part away read
 * nothing.
 *
 * What PHP shows of an object without asking it (`var_export`, `(array)`, reflection, `==` between two requests)
 * shows what stands for a part nobody read.
 */
abstract class AmContext extends AmObject
{
    public function &__get(string $name): mixed
    {
        $held = &parent::__get($name);
        if ($held instanceof AmUnread) {
            // Read into its place : who reads it next finds the part itself.
            $held = $held->value();
        }
        return $held;
    }

    public function &offsetGet(mixed $offset): mixed
    {
        $held = &parent::offsetGet($offset);
        if ($held instanceof AmUnread) {
            $held = $held->value();
        }
        return $held;
    }

    /** Every part which waits is read : for what looks at all of them. */
    private function readAll(): void
    {
        foreach (parent::all() as $name => $held) {
            if ($held instanceof AmUnread) {
                parent::offsetSet($name, $held->value());
            }
        }
    }

    /** @return Iterator<array-key, mixed> */
    public function getIterator(): Iterator
    {
        $this->readAll();
        return parent::getIterator();
    }

    public function jsonSerialize(): mixed
    {
        $this->readAll();
        return parent::jsonSerialize();
    }

    /** @return array<array-key, mixed> */
    public function all(): array
    {
        $this->readAll();
        return parent::all();
    }

    public function get(string $name, mixed $default = null): mixed
    {
        $held = parent::get($name, $default);
        return $held instanceof AmUnread ? $this->__get($name) : $held;
    }

    /** @return array<array-key, mixed> */
    public function toArray(): array
    {
        $this->readAll();
        return parent::toArray();
    }

    /**
     * What `var_dump` and `print_r` show : the parts themselves, as an object which holds them shows them.
     *
     * @return array<string, mixed>
     */
    public function __debugInfo(): array
    {
        $this->readAll();
        return ["\0AmObject\0data" => parent::all()];
    }

    /**
     * What `serialize` writes : the parts themselves, as an object which holds them is written.
     *
     * @return array<string, mixed>
     */
    public function __serialize(): array
    {
        $this->readAll();
        return ["\0AmObject\0data" => parent::all()];
    }
}

function am_wrap(mixed $value): mixed
{
    // An object of JSON which is one already stays the one it is.
    if ($value instanceof AmObject) {
        return $value;
    }
    if ($value instanceof stdClass) {
        return new AmObject(am_wrap_items(get_object_vars($value)));
    }
    return is_array($value) ? am_wrap_items($value) : $value;
}

/**
 * The items of a list or of an object of JSON, each as `am_wrap` gives it. Most hold texts and numbers only : they
 * are given as they are, nothing is copied. With an item which holds values itself the items are put into an array
 * of their own, never written into the one they came in : that one may be the code's own.
 *
 * @param array<array-key, mixed> $items
 * @return array<array-key, mixed>
 */
function am_wrap_items(array $items): array
{
    foreach ($items as $item) {
        if (is_array($item) || is_object($item)) {
            $wrapped = [];
            foreach ($items as $key => $item) {
                $wrapped[$key] = is_array($item) || is_object($item) ? am_wrap($item) : $item;
            }
            return $wrapped;
        }
    }
    return $items;
}

function am_decode(string $json): mixed
{
    return am_wrap(json_decode($json, false, 512, JSON_THROW_ON_ERROR | JSON_BIGINT_AS_STRING));
}

/**
 * What a call answers, where the API says which keys it has : the object of JSON it is, with those keys as documented
 * properties (`$changed->updatedRowsCount`). A key it has besides is read as a key of any object.
 */
abstract class AmGiven extends AmObject
{
    /**
     * The keys which hold what an API describes too, each with the class which reads it.
     *
     * @var array<string, class-string<AmGiven>>
     */
    protected const SHAPES = [];

    /** What the backend answered, as this : an empty one for what is no object. */
    public static function of(mixed $answered): static
    {
        $data = match (true) {
            $answered instanceof AmObject => $answered->all(),
            is_array($answered) && !array_is_list($answered) => $answered,
            default => [],
        };
        foreach (static::SHAPES as $key => $class) {
            $held = $data[$key] ?? null;
            if (is_array($held) && array_is_list($held)) {
                $data[$key] = array_map($class::of(...), $held);
            } elseif ($held !== null) {
                $data[$key] = $class::of($held);
            }
        }
        return new static($data);
    }
}

/**
 * Errors : what a call of `$g->sys` throws when it fails, and what code throws to answer with errors.
 *
 *     throw new AmErrors('The order is closed.', 409);
 *     throw new AmErrors([['code' => 400, 'message' => "'qty' is missing."]]);
 *
 * A call which failed is caught with its errors : `$refused->getCode()`, `$refused->getMessage()`,
 * `$refused->errors[0]->field`.
 */
class AmErrors extends RuntimeException
{
    /** @var list<ResponseError> Every error, each with its `code`, its `message` and what else the API says of it. */
    public array $errors;

    /** @param string|array<int|string, mixed>|AmObject $errors A message, an error, or a list of errors. */
    public function __construct(string|array|AmObject $errors = 'Error in code.', int $code = 500)
    {
        if (is_string($errors)) {
            $errors = [['code' => $code, 'message' => $errors]];
        } elseif ($errors instanceof AmObject || !array_is_list($errors)) {
            $errors = [$errors];
        }
        $this->errors = array_map(static fn ($error) => ResponseError::of(is_string($error) ? ['code' => $code, 'message' => $error] : $error), $errors);
        // What the first error says, as it was given : a message which is no text is written as JSON.
        $first = $this->errors[0] ?? new ResponseError();
        $message = $first['message'] ?? 'Error in code.';
        $of = $first['code'];
        parent::__construct(is_string($message) ? $message : (string) json_encode($message), is_int($of) ? $of : $code);
    }
}

// ───────────────────────────────────────── what a call takes, what it answers ─────────────────────────────────────────

/**
 * What a call takes : the object of JSON which is sent, made of named arguments
 * (`new GetAll('mongodb', 'shop', 'products', limit: 10)`). An argument which is left out, or is `null`, is no key of
 * it.
 */
abstract class AmParams implements JsonSerializable
{
    /**
     * The keys which are set, as the API takes them.
     *
     * @var array<string, mixed>
     */
    protected array $keys = [];

    /** What comes first : every key at once (an array, as the API takes them), or the first key it is made with. */
    protected function first(?string $key, mixed $value): void
    {
        if ($value instanceof AmParams) {
            $this->keys = $value->keys;
        } elseif ($value instanceof AmObject) {
            $this->keys = $value->all();
        } elseif (is_array($value)) {
            /** @var array<string, mixed> $value The keys, as the API takes them. */
            $this->keys = $value;
        } elseif ($value !== null) {
            if ($key === null) {
                throw new InvalidArgumentException(static::class . ' takes its keys by their names, or an array of them : not ' . get_debug_type($value) . '.');
            }
            $this->keys[$key] = $value;
        }
    }

    protected function put(string $key, mixed $value): void
    {
        if ($value !== null) {
            $this->keys[$key] = $value;
        }
    }

    /** A key which is written under another one : `find` under `queryParams`. */
    protected function under(string $parent, string $key, mixed $value): void
    {
        if ($value === null) {
            return;
        }
        $inner = $this->keys[$parent] ?? [];
        if ($inner instanceof AmObject) {
            $inner = $inner->all();
        }
        $inner = is_array($inner) ? $inner : [];
        $inner[$key] = $value;
        $this->keys[$parent] = $inner;
    }

    /** @param array<string, mixed> $other Keys which have no argument, as the API takes them. */
    protected function more(array $other): void
    {
        foreach ($other as $key => $value) {
            $this->keys[$key] = $value;
        }
    }

    /**
     * The keys which are set, as the API takes them.
     *
     * @return array<string, mixed>
     */
    public function toArray(): array
    {
        return $this->keys;
    }

    public function jsonSerialize(): mixed
    {
        return (object) $this->keys;
    }
}

/**
 * What a save answers : the row which was saved when one row was given, the rows when a list was. A save made with
 * `returnData: false` answers how many rows it saved, and no row.
 *
 *     $saved = $g->sys->db->saveSingleOrMultiple('mongodb', 'shop', 'products', ['name' => 'Pen']);
 *     $saved->row()->_id;
 *     foreach ($saved->rows() as $row) { … }
 */
final class AmSaved implements JsonSerializable
{
    /** @param mixed $raw What the API answered, as it is : an object for one row, a list for several. */
    public function __construct(public readonly mixed $raw)
    {
    }

    /** Whether several rows were saved : a list was given. */
    public function isList(): bool
    {
        return is_array($this->raw);
    }

    /** The saved row : the first one when several were saved. An empty row when none was. */
    public function row(): AmObject
    {
        return $this->rows()[0] ?? new AmObject();
    }

    /** @return list<AmObject> The saved rows : one when one row was saved, none when the save answered how many it saved. */
    public function rows(): array
    {
        if ($this->isCount()) {
            return [];
        }
        if (is_array($this->raw)) {
            return array_values(array_filter($this->raw, static fn ($row) => $row instanceof AmObject));
        }
        return $this->raw instanceof AmObject ? [$this->raw] : [];
    }

    /** Whether the save answered how many rows it saved, and no row (`returnData: false`). */
    public function isCount(): bool
    {
        return $this->counted() !== null;
    }

    /** How many rows were saved : what a save with `returnData: false` answers, the rows answered otherwise. */
    public function savedRowsCount(): int
    {
        return $this->counted() ?? count($this->rows());
    }

    /** What a save with `returnData: false` answered : null when the answer is rows. */
    private function counted(): ?int
    {
        if (!($this->raw instanceof AmObject) || count($this->raw) !== 1) {
            return null;
        }
        $count = $this->raw->get('savedRowsCount');
        return is_numeric($count) ? (int) $count : null;
    }

    public function jsonSerialize(): mixed
    {
        return $this->raw;
    }
}

/**
 * Bytes, where a text of PHP would be taken for a text : what `main` returns, or what `$g->res->output` is given, is
 * then the answer of the API as these bytes (a picture a proxy of files sends), under the kind of content the code
 * names. Anywhere else they are written as their base64, as JSON writes bytes.
 *
 *     $g->res->contentType = 'image/png';
 *     return new AmBytes(file_get_contents('logo.png'));
 */
final class AmBytes implements JsonSerializable
{
    /** @param string $bytes The bytes, as PHP holds them : in a text. */
    public function __construct(public readonly string $bytes)
    {
    }

    public function jsonSerialize(): mixed
    {
        return base64_encode($this->bytes);
    }
}

/** What the calls of a run go through : the runner makes one for each run. */
interface AmLink
{
    /**
     * Calls an API of the backend by its name (`db.getAll`) : what it answers, or its errors thrown.
     *
     * @param list<mixed> $args What the call is sent, in order.
     */
    public function call(string $api, array $args): mixed;

    /** Calls an API which hands its rows over as they arrive : each goes to `$each`. */
    public function stream(string $api, mixed $query, callable $each): void;
}

/**
 * A part of `$g->sys` (`$g->sys->db`, `$g->sys->system`…) : its calls are its methods. A method which is not there
 * is said with the ones which are.
 */
abstract class AmPart
{
    /** How the code names the part. */
    protected const PATH = '$g->sys';

    public function __construct(protected AmLink $link)
    {
    }

    /** @param list<mixed> $args */
    public function __call(string $name, array $args): mixed
    {
        $known = array_values(array_filter(get_class_methods($this), static fn (string $method) => !str_starts_with($method, '__')));
        sort($known);
        throw new BadMethodCallException(static::PATH . " has no method '$name'. Its methods are : " . implode(', ', $known) . '.');
    }
}

// ───────────────────────────────────────── what reads an answer ─────────────────────────────────────────

function am_text(mixed $value): string
{
    return is_string($value) ? $value : '';
}

function am_text_or_null(mixed $value): ?string
{
    return is_string($value) ? $value : null;
}

function am_whole(mixed $value): int
{
    return is_int($value) || is_float($value) ? (int) $value : 0;
}

function am_number(mixed $value): float
{
    return is_int($value) || is_float($value) ? (float) $value : 0.0;
}

function am_flag(mixed $value): bool
{
    return $value === true;
}

/** A row which may not be there : nothing for what is no object. */
function am_row(mixed $value): ?AmObject
{
    return $value instanceof AmObject ? $value : null;
}

/**
 * A list : an empty one for what is none.
 *
 * @return list<mixed>
 */
function am_values(mixed $value): array
{
    return is_array($value) ? array_values($value) : [];
}

/**
 * Rows, or other objects of JSON : the list a call which gives them answers, an empty one for what is none.
 *
 * @return list<AmObject>
 */
function am_rows(mixed $value): array
{
    /** @var list<AmObject> $rows What such a call answers is a list of objects. */
    $rows = is_array($value) ? array_values($value) : [];
    return $rows;
}

/** @return list<string> */
function am_texts(mixed $value): array
{
    return is_array($value) ? array_values(array_filter($value, 'is_string')) : [];
}

/**
 * A list of what `$read` reads of each item of a list.
 *
 * @template T
 * @param callable(mixed): T $read
 * @return list<T>
 */
function am_listed(mixed $value, callable $read): array
{
    return is_array($value) ? array_map($read, array_values($value)) : [];
}

/**
 * The arguments of a call : what was left out after the last one which was given is not sent.
 *
 * @return list<mixed>
 */
function am_args(mixed ...$given): array
{
    $given = array_values($given);
    while ($given && end($given) === null) {
        array_pop($given);
    }
    return $given;
}

// ───────────────────────────────────────── g ─────────────────────────────────────────

/** `$g->sys` : the calls of the server, each with its types. */
final class AmSys
{
    /** The calls of the tables : `$g->sys->db->getAll(…)`, `$g->sys->db->gen` for the generated APIs. */
    public readonly AmDb $db;
    /** The calls of the system : secrets, tokens, events, indexes, other APIs. */
    public readonly AmSystem $system;
    /** The cache : keys with a time to live, and the cached answers of the APIs. */
    public readonly AmCache $cache;
    /** What a test case uses : it runs a custom API, and mocks the calls of `$g->sys`. */
    public readonly AmTest $test;

    public function __construct(private AmLink $link)
    {
        $this->db = new AmDb($link);
        $this->system = new AmSystem($link);
        $this->cache = new AmCache($link);
        $this->test = new AmTest($link);
    }

    /**
     * Calls an API of the backend by its name, with its arguments as they are :
     * `$g->sys->call('db.getById', ['collection' => 'users', 'id' => 5])`. What is answered is given as it is.
     */
    public function call(string $api, mixed ...$args): mixed
    {
        return $this->link->call($api, array_values($args));
    }
}

/**
 * `$g->logger` : what it is given goes to the logs of the answer. Several values are written on one line, an object
 * or a list as JSON.
 */
final class AmLogger
{
    /** @param Closure(array<int|string, mixed>): void $write What writes a line of the logs, of its parts. */
    public function __construct(private Closure $write)
    {
    }

    public function log(mixed ...$parts): void
    {
        ($this->write)($parts);
    }

    public function debug(mixed ...$parts): void
    {
        ($this->write)($parts);
    }

    public function info(mixed ...$parts): void
    {
        ($this->write)($parts);
    }

    public function warn(mixed ...$parts): void
    {
        ($this->write)($parts);
    }

    public function warning(mixed ...$parts): void
    {
        ($this->write)($parts);
    }

    public function error(mixed ...$parts): void
    {
        ($this->write)($parts);
    }

    /** @param list<mixed> $parts */
    public function __call(string $level, array $parts): void
    {
        throw new BadMethodCallException("\$g->logger has no method '$level'. Its methods are : log, debug, info, warn, error.");
    }
}

/** What the code of an account gets : `$g->req`, `$g->res`, `$g->sys`, `$g->logger`, `$g->shared`. */
final class AmG
{
    public function __construct(
        /** The request : `$g->req->body`, `$g->req->query`, `$g->req->params`, `$g->req->headers`. */
        public AmRequest $req,
        /** The answer : `$g->res->statusCode = 201`, `$g->res->headers['x-one'] = 'a'`. */
        public AmResponse $res,
        /** The calls of the server : `$g->sys->db`, `$g->sys->system`, `$g->sys->cache`, `$g->sys->test`. */
        public readonly AmSys $sys,
        /** The logs of the answer. */
        public readonly AmLogger $logger,
        /** What all the code of the sandbox shares : one object for every run. */
        public AmObject $shared,
    ) {
    }
}
