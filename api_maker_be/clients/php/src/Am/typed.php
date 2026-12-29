<?php
/**
 * The typed calls of `$g`, with the types of PHP. Written from types.ts : do not edit.
 *
 * What each call of `$g->sys` takes and answers, the request and the answer : the classes the code of an account
 * names, next to the ones of `am.php`.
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

// ───────────────────────────────────────── what the calls take ─────────────────────────────────────────

/**
 * What `getAll` and `getAllByStream` take : the table, and which of its rows.
 *
 *     new GetAll('mongodb', 'shop', 'products')
 */
final class GetAll extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a GetAll.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $find The filter : a value per column, MongoDB operators ($gte,
     *     $in, $or...), dotted keys for related tables.
     * @param int|null $skip Rows to leave out first.
     * @param int|null $limit At most this many rows.
     * @param mixed $sort "-last_update,first_name" (- for descending), or `{ last_update: -1 }`.
     * @param mixed $select "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
     * @param mixed $deep Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col:
     *     'customers' }]`.
     * @param bool|null $getTotalCount true : the full response holds `totalCount`, the rows `find` matches
     *     before skip and limit.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        ?int $skip = null,
        ?int $limit = null,
        mixed $sort = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $getTotalCount = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('table', $table);
        $this->put('noCycle', $noCycle);
        $this->put('skipHookRunning', $skipHookRunning);
        $this->put('headers', $headers);
        $this->under('queryParams', 'find', $find);
        $this->under('queryParams', 'skip', $skip);
        $this->under('queryParams', 'limit', $limit);
        $this->under('queryParams', 'sort', $sort);
        $this->under('queryParams', 'select', $select);
        $this->under('queryParams', 'deep', $deep);
        $this->under('queryParams', 'getTotalCount', $getTotalCount);
        $this->more($other);
    }
}

/**
 * What `getById` takes : the table, and the id of the row.
 *
 *     new GetById('mongodb', 'shop', 'products', 1)
 */
final class GetById extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a GetById.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param mixed $id Value of the primary key, or of the column `primaryKey`. Required.
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param string|null $primaryKey Another column to find the row by.
     * @param mixed $select "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
     * @param mixed $deep Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col:
     *     'customers' }]`.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?string $primaryKey = null,
        mixed $select = null,
        mixed $deep = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('table', $table);
        $this->put('noCycle', $noCycle);
        $this->put('skipHookRunning', $skipHookRunning);
        $this->put('headers', $headers);
        $this->put('id', $id);
        $this->put('primaryKey', $primaryKey);
        $this->put('select', $select);
        $this->put('deep', $deep);
        $this->more($other);
    }
}

/**
 * What `saveSingleOrMultiple` and `masterSave` take : the table, and the row or the rows to save.
 *
 *     new Save('mongodb', 'shop', 'products', ['name' => 'Pen'])
 */
final class Save extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Save.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param mixed $saveData The row to save (an object), or the rows (an array).
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param bool|null $skipConcurrencyControl Default true, if true, it will allow update by id & replace by
     *     id & master save without version field and it will not throw error when version is different.
     * @param bool|null $returnData Default true : the saved rows are returned. false : only `{ savedRowsCount
     *     }`, and the rows are not read back.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $saveData = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?bool $skipConcurrencyControl = null,
        ?bool $returnData = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('table', $table);
        $this->put('noCycle', $noCycle);
        $this->put('skipHookRunning', $skipHookRunning);
        $this->put('headers', $headers);
        $this->put('saveData', $saveData);
        $this->put('skipConcurrencyControl', $skipConcurrencyControl);
        $this->put('returnData', $returnData);
        $this->more($other);
    }
}

/**
 * What `query` and `queryByStream` take : the table, and which of its rows.
 *
 *     new Query('mongodb', 'shop', 'products')
 */
final class Query extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Query.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $find The filter : a value per column, MongoDB operators ($gte,
     *     $in, $or...), dotted keys for related tables.
     * @param mixed $sort "-last_update,first_name" (- for descending), or `{ last_update: -1 }`.
     * @param int|null $skip Rows to leave out first.
     * @param int|null $limit At most this many rows.
     * @param mixed $select "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
     * @param mixed $deep Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col:
     *     'customers' }]`.
     * @param mixed $groupBy SQL databases : the columns the rows are grouped by.
     * @param bool|null $getTotalCount true : the full response holds `totalCount`, the rows `find` matches
     *     before skip and limit.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        mixed $sort = null,
        ?int $skip = null,
        ?int $limit = null,
        mixed $select = null,
        mixed $deep = null,
        mixed $groupBy = null,
        ?bool $getTotalCount = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('table', $table);
        $this->put('noCycle', $noCycle);
        $this->put('skipHookRunning', $skipHookRunning);
        $this->put('headers', $headers);
        $this->put('find', $find);
        $this->put('sort', $sort);
        $this->put('skip', $skip);
        $this->put('limit', $limit);
        $this->put('select', $select);
        $this->put('deep', $deep);
        $this->put('groupBy', $groupBy);
        $this->put('getTotalCount', $getTotalCount);
        $this->more($other);
    }
}

/**
 * What `count` takes : the table, and which of its rows are counted.
 *
 *     new Count('mongodb', 'shop', 'products')
 */
final class Count extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Count.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $find The rows to count. Without it, the whole table.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('table', $table);
        $this->put('noCycle', $noCycle);
        $this->put('skipHookRunning', $skipHookRunning);
        $this->put('headers', $headers);
        $this->put('find', $find);
        $this->more($other);
    }
}

/**
 * What `updateById` and `replaceById` take : the table, the id of the row and its new values.
 *
 *     new UpdateById('mongodb', 'shop', 'products', 1)
 */
final class UpdateById extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a UpdateById.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param mixed $id Value of the primary key, or of the column `primaryKey`.
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $updateData The columns to change (update by id), or the whole
     *     new row (replace by id).
     * @param string|null $primaryKey Another column to find the row by.
     * @param bool|null $upsert true : inserts the row when there is none with this id.
     * @param string|null $returnDocument 'before' : answer with the row as it was before the change. 'after' by
     *     default.
     * @param mixed $select "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
     * @param mixed $deep Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col:
     *     'customers' }]`.
     * @param bool|null $throwErrorIfRecordNotFound System will throw when record not found for the operation
     * @param bool|null $skipConcurrencyControl Default true, if true, it will allow update by id & replace by
     *     id & master save without version field and it will not throw error when version is different.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $updateData = null,
        ?string $primaryKey = null,
        ?bool $upsert = null,
        ?string $returnDocument = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $throwErrorIfRecordNotFound = null,
        ?bool $skipConcurrencyControl = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('table', $table);
        $this->put('noCycle', $noCycle);
        $this->put('skipHookRunning', $skipHookRunning);
        $this->put('headers', $headers);
        $this->put('id', $id);
        $this->put('updateData', $updateData);
        $this->put('primaryKey', $primaryKey);
        $this->put('upsert', $upsert);
        $this->put('returnDocument', $returnDocument);
        $this->put('select', $select);
        $this->put('deep', $deep);
        $this->put('throwErrorIfRecordNotFound', $throwErrorIfRecordNotFound);
        $this->put('skipConcurrencyControl', $skipConcurrencyControl);
        $this->more($other);
    }
}

/**
 * What `updateMany` takes : the table, which of its rows change, and their new values.
 *
 *     new UpdateMany('mongodb', 'shop', 'products')
 */
final class UpdateMany extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a UpdateMany.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $find The rows to change. `{}` : every row. Required.
     * @param mixed $updateData The columns to change, with their new values. Required.
     * @param bool|null $returnData Default false. true : `updatedRows` is returned too, the rows `find` matched
     *     as they are after the update.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        mixed $updateData = null,
        ?bool $returnData = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('table', $table);
        $this->put('noCycle', $noCycle);
        $this->put('skipHookRunning', $skipHookRunning);
        $this->put('headers', $headers);
        $this->put('find', $find);
        $this->put('updateData', $updateData);
        $this->put('returnData', $returnData);
        $this->more($other);
    }
}

/**
 * What `aggregate` takes : the collection, and the stages of the pipeline.
 *
 *     new Aggregate('mongodb', 'shop', 'products')
 */
final class Aggregate extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Aggregate.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param list<array<string, mixed>|AmObject>|null $aggregateQuery The pipeline, an array of stages : `[{
     *     $match: { ... } }, { $group: { ... } }]`.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?array $aggregateQuery = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('table', $table);
        $this->put('noCycle', $noCycle);
        $this->put('skipHookRunning', $skipHookRunning);
        $this->put('headers', $headers);
        $this->put('aggregateQuery', $aggregateQuery);
        $this->more($other);
    }
}

/**
 * What `removeById` takes : the table, and the id of the row.
 *
 *     new RemoveById('mongodb', 'shop', 'products', 1)
 */
final class RemoveById extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a RemoveById.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param mixed $id Value of the primary key, or of the column `primaryKey`.
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param string|null $primaryKey Another column to find the row by.
     * @param mixed $select "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
     * @param mixed $deep Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col:
     *     'customers' }]`.
     * @param bool|null $throwErrorIfRecordNotFound System will throw when record not found for the operation
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?string $primaryKey = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $throwErrorIfRecordNotFound = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('table', $table);
        $this->put('noCycle', $noCycle);
        $this->put('skipHookRunning', $skipHookRunning);
        $this->put('headers', $headers);
        $this->put('id', $id);
        $this->put('primaryKey', $primaryKey);
        $this->put('select', $select);
        $this->put('deep', $deep);
        $this->put('throwErrorIfRecordNotFound', $throwErrorIfRecordNotFound);
        $this->more($other);
    }
}

/**
 * What `removeByQuery` takes : the table, and which of its rows are removed.
 *
 *     new RemoveByQuery('mongodb', 'shop', 'products')
 */
final class RemoveByQuery extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a RemoveByQuery.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $find The rows to remove. Without it, or with `{}`, every row
     *     of the table.
     * @param bool|null $returnData Default false : only `deletedRowsCount` is returned. true : `deletedRows`
     *     and `ids` too, the rows read before they go.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        ?bool $returnData = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('table', $table);
        $this->put('noCycle', $noCycle);
        $this->put('skipHookRunning', $skipHookRunning);
        $this->put('headers', $headers);
        $this->put('find', $find);
        $this->put('returnData', $returnData);
        $this->more($other);
    }
}

/**
 * What `distinct` and `distinctQuery` take : the table, and the column whose values are asked for.
 *
 *     new Distinct('mongodb', 'shop', 'products', 'category')
 */
final class Distinct extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Distinct.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $distinctField The column, or the columns of a combination : "first_name,pincode".
     *     Required.
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param mixed $order 'asc' (default) or 'desc', one per column : "asc,desc". Also 1 / -1, true / false.
     * @param array<string, mixed>|AmObject|null $find The rows to look at (distinctQuery).
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $distinctField = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        mixed $order = null,
        array|AmObject|null $find = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('table', $table);
        $this->put('noCycle', $noCycle);
        $this->put('skipHookRunning', $skipHookRunning);
        $this->put('headers', $headers);
        $this->put('distinctField', $distinctField);
        $this->put('order', $order);
        $this->put('find', $find);
        $this->more($other);
    }
}

/**
 * What `arrayOperations` takes : the collection, which of its rows change, and what is done to their lists.
 *
 *     new ArrayOperations('mongodb', 'shop', 'products')
 */
final class ArrayOperations extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a ArrayOperations.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $find The rows to change. Required.
     * @param mixed $select The fields of the rows to answer with. Not sent by g.sys.db.arrayOperations : its
     *     rows hold `_id` and the changed field.
     * @param list<ArrayOperation|array<string, mixed>>|null $operations Run one after the other, each on every
     *     row `find` matches. Required.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        mixed $select = null,
        ?array $operations = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('table', $table);
        $this->put('noCycle', $noCycle);
        $this->put('skipHookRunning', $skipHookRunning);
        $this->put('headers', $headers);
        $this->put('find', $find);
        $this->put('select', $select);
        $this->put('operations', $operations);
        $this->more($other);
    }
}

/**
 * One change of a list of the rows `arrayOperations` changes.
 *
 *     new ArrayOperation('push', 'tags')
 */
final class ArrayOperation extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $operation Type of array operation to perform.
     *     Or every key at once, as the API takes them : an array, a ArrayOperation.
     * @param string|null $path Field path to the array being modified.
     * @param list<mixed>|null $dataToPush Data to push into the array ($push operation).
     * @param mixed $queryToRemove Query to identify items to remove from array ($pull operation).
     * @param list<mixed>|null $dataToPull Array of items to remove from array ($pullAll operation).
     * @param int|null $direction Direction for pop operation. -1: Remove first element, 1: Remove last element.
     * @param int|null $position Position for inserting data in push operation. Used with $each operator when
     *     dataToPush is an array.
     * @param int|null $slice Number of elements to keep in array after push. Must be used with $each operator.
     *     Positive: Keep first N elements, Negative: Keep last N elements.
     * @param int|null $sort Sort order to apply after push. Must be used with $each operator.
     * @param mixed $dataToSet Object to be used with $set operator for updating array elements.
     * @param list<mixed>|null $arrayFilters Array of filter objects for identifying specific array elements.
     *     Used with $set operator to conditionally update array items.
     * @param bool|null $upsert When true and value not found in $set operation, inserts new value.
     *     Default : false
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $operation = null,
        ?string $path = null,
        ?array $dataToPush = null,
        mixed $queryToRemove = null,
        ?array $dataToPull = null,
        ?int $direction = null,
        ?int $position = null,
        ?int $slice = null,
        ?int $sort = null,
        mixed $dataToSet = null,
        ?array $arrayFilters = null,
        ?bool $upsert = null,
        array $other = [],
    )
    {
        $this->first('operation', $operation);
        $this->put('path', $path);
        $this->put('dataToPush', $dataToPush);
        $this->put('queryToRemove', $queryToRemove);
        $this->put('dataToPull', $dataToPull);
        $this->put('direction', $direction);
        $this->put('position', $position);
        $this->put('slice', $slice);
        $this->put('sort', $sort);
        $this->put('dataToSet', $dataToSet);
        $this->put('arrayFilters', $arrayFilters);
        $this->put('upsert', $upsert);
        $this->more($other);
    }
}

/**
 * One item of `deep` : the column whose id is replaced by the row it names.
 *
 *     new DeepItem('customer_id')
 */
final class DeepItem extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $sKey The column of this table which holds the
     *     id of the related row (the source key). Required. Required. Or every key at once, as the API takes them :
     *     an array, a DeepItem.
     * @param string|null $sKeyColumnVirtualLinker Source column for virtual field deep population. Specifies
     *     which column value is used to compare with t_keyColumnVirtualLinker in the target collection.
     * @param string|null $tInstance Instance of the related table. The one of this table when absent.
     * @param string|null $tDb Database of the related table. The one of this table when absent.
     * @param string|null $tCol The related table or collection. Not needed when the schema of `s_key` names it.
     * @param string|null $tKey The column of the related table to match. Its primary key when absent.
     * @param string|null $tKeyColumnVirtualLinker Column in target table that holds data linking to the current
     *     table.
     * @param mixed $deep Nested deep population configuration.
     * @param mixed $select Fields to select from the populated data.
     * @param bool|null $isMultiple When true, populates as an array of objects; otherwise as a single object.
     * @param mixed $find Filter criteria for the populated data.
     * @param mixed $sort Sort order for the populated data.
     * @param int|null $skip Number of records to skip in the populated data. Note: Cannot be directly supported
     *     in queries because all IDs are fetched at once. Skip and limit are processed while setting multiple data.
     * @param int|null $limit Maximum number of records in the populated data. Note: Cannot be directly
     *     supported in queries because all IDs are fetched at once. Skip and limit are processed while setting
     *     multiple data.
     * @param string|null $fetchingTechnique Data fetching strategy for virtual fields (isVirtualField: true).
     *     - `chunk`: Fetches data in chunks from database (default method with chunk size = 1000)
     *     - `one_by_one`: Fetches nested data individually for each object (use when applying limit & skip with
     *     large datasets)
     * @param array<string, mixed>|AmObject|null $fetchingTechniqueSettings Configuration options for the
     *     fetching technique. Only applicable when field has isVirtualField: true in schema.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $sKey = null,
        ?string $sKeyColumnVirtualLinker = null,
        ?string $tInstance = null,
        ?string $tDb = null,
        ?string $tCol = null,
        ?string $tKey = null,
        ?string $tKeyColumnVirtualLinker = null,
        mixed $deep = null,
        mixed $select = null,
        ?bool $isMultiple = null,
        mixed $find = null,
        mixed $sort = null,
        ?int $skip = null,
        ?int $limit = null,
        ?string $fetchingTechnique = null,
        array|AmObject|null $fetchingTechniqueSettings = null,
        array $other = [],
    )
    {
        $this->first('s_key', $sKey);
        $this->put('s_keyColumnVirtualLinker', $sKeyColumnVirtualLinker);
        $this->put('t_instance', $tInstance);
        $this->put('t_db', $tDb);
        $this->put('t_col', $tCol);
        $this->put('t_key', $tKey);
        $this->put('t_keyColumnVirtualLinker', $tKeyColumnVirtualLinker);
        $this->put('deep', $deep);
        $this->put('select', $select);
        $this->put('isMultiple', $isMultiple);
        $this->put('find', $find);
        $this->put('sort', $sort);
        $this->put('skip', $skip);
        $this->put('limit', $limit);
        $this->put('fetchingTechnique', $fetchingTechnique);
        $this->put('fetchingTechniqueSettings', $fetchingTechniqueSettings);
        $this->more($other);
    }
}

/**
 * What `callExternalApi` takes : the request of HTTP to send.
 *
 *     new CallExternalApi('https://api.example.com/customers/42')
 */
final class CallExternalApi extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $url Target API endpoint URL. Required. Or
     *     every key at once, as the API takes them : an array, a CallExternalApi.
     * @param string|null $method HTTP method for the request.
     *     Default : 'GET'
     * @param int|null $timeout Request timeout in milliseconds.
     * @param mixed $body Request body payload : an object or an array is sent as JSON, a text as it is.
     *     `bodyType` sends it as a form, as a form of several parts with files, as XML or as bytes.
     * @param array<string, mixed>|AmObject|null $queryParams URL query parameters.
     * @param array<string, mixed>|AmObject|null $headers HTTP request headers.
     * @param string|null $id Unique identifier for this API call (useful for referencing in pre/post
     *     processing).
     * @param list<DataProcess|array<string, mixed>>|null $preProcess Data transformations to apply before
     *     making the request.
     * @param list<DataProcess|array<string, mixed>>|null $postProcess Data transformations to apply after
     *     receiving the response.
     * @param array<string, mixed>|AmObject|null $pathParams Values for the placeholders of the URL : `{ id: 42
     *     }` fills `:id` and `{id}` of 'https://api.example.com/customers/:id'. Each value is written as a part of
     *     a path (`a/b` is `a%2Fb`).
     * @param string|null $queryArrayFormat How a list of `queryParams` is written : 'json' is `ids=[1,2]`,
     *     'repeat' is `ids=1&ids=2`, 'brackets' is `ids[]=1&ids[]=2`, 'comma' is `ids=1,2`.
     *     Default : 'json'
     * @param string|null $bodyType The form the body is sent in : 'json', 'form'
     *     (application/x-www-form-urlencoded), 'multipart' (multipart/form-data : every key of the body is a field,
     *     and `{ file: 'reports/a.pdf' }` a file of the uploads folder), 'text', 'xml', or 'binary' (bytes, their
     *     Base64 text, or `{ file }`). Without it an object is sent as JSON, or as the form its `content-type`
     *     header names, and a text as it is.
     * @param array<string, mixed>|AmObject|null $auth Who asks : `{ type: 'basic', username, password }`, `{
     *     type: 'bearer', token }`, `{ type: 'apiKey', name, value, in: 'header' | 'query' }`, or `{ type:
     *     'oauth2', tokenUrl, clientId, clientSecret, scope }`, whose token is asked for, kept until it ends and
     *     renewed when the API refuses it.
     * @param string|null $responseType How the body of the answer is given : 'auto' (JSON when it is JSON, else
     *     its text, and its bytes when it is no text), 'json' (anything else is an error), 'text', 'base64' (its
     *     bytes as Base64 text) or 'buffer' (its bytes).
     *     Default : 'auto'
     * @param mixed $download Saves the body of the answer as a file of the uploads folder, and answers with
     *     `file` : `true` for a place of its own, the place of the file ('reports/a.pdf'), a folder ('reports/'),
     *     or `{ path, fileName }`. Redirects are followed. An answer whose status is not 200 to 299 is no file : it
     *     is given as any other answer.
     * @param mixed $followRedirects Follows the redirects of the answer : `true` for 10 at most, or how many.
     *     Another server is not sent the `authorization` and `cookie` headers.
     *     Default : false
     * @param mixed $retry Sends the request again when it failed : how many times, or `{ count, delay, factor,
     *     maxDelay, statusCodes, onNetworkError }`. The statuses 408, 429, 500, 502, 503 and 504 are tried again,
     *     and a request which got no answer ; a `Retry-After` header of the answer is waited for.
     * @param bool|null $throwOnError Throws when the status of the answer is 400 or above : the error has the
     *     status as its `code`, and the `statusCode`, the `headers` and the `body` of the answer.
     *     Default : false
     * @param bool|null $allowFailure The call may fail : a failure is not thrown, the answer has `ok: false`
     *     and the `error`, and the calls after it run.
     *     Default : false
     * @param int|null $maxResponseSize The most bytes of the answer : 64 MB when it is not given, 2 GB for a
     *     `download`.
     * @param bool|null $onlyPublicAddresses The address has to be on the internet : for one somebody typed (a
     *     webhook, a domain). The server looks it up once and refuses it when it leads to the machine itself, to a
     *     private network or to the metadata of a cloud, and so does each redirect which is followed. The error
     *     says no more than that.
     *     Default : false
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $url = null,
        ?string $method = null,
        ?int $timeout = null,
        mixed $body = null,
        array|AmObject|null $queryParams = null,
        array|AmObject|null $headers = null,
        ?string $id = null,
        ?array $preProcess = null,
        ?array $postProcess = null,
        array|AmObject|null $pathParams = null,
        ?string $queryArrayFormat = null,
        ?string $bodyType = null,
        array|AmObject|null $auth = null,
        ?string $responseType = null,
        mixed $download = null,
        mixed $followRedirects = null,
        mixed $retry = null,
        ?bool $throwOnError = null,
        ?bool $allowFailure = null,
        ?int $maxResponseSize = null,
        ?bool $onlyPublicAddresses = null,
        array $other = [],
    )
    {
        $this->first('url', $url);
        $this->put('method', $method);
        $this->put('timeout', $timeout);
        $this->put('body', $body);
        $this->put('queryParams', $queryParams);
        $this->put('headers', $headers);
        $this->put('id', $id);
        $this->put('preProcess', $preProcess);
        $this->put('postProcess', $postProcess);
        $this->put('pathParams', $pathParams);
        $this->put('queryArrayFormat', $queryArrayFormat);
        $this->put('bodyType', $bodyType);
        $this->put('auth', $auth);
        $this->put('responseType', $responseType);
        $this->put('download', $download);
        $this->put('followRedirects', $followRedirects);
        $this->put('retry', $retry);
        $this->put('throwOnError', $throwOnError);
        $this->put('allowFailure', $allowFailure);
        $this->put('maxResponseSize', $maxResponseSize);
        $this->put('onlyPublicAddresses', $onlyPublicAddresses);
        $this->more($other);
    }
}

/**
 * A value copied between the calls of `callExternalApi`.
 *
 *     new DataProcess('saveApi.output.body.id', 'setApi.body.customerId')
 */
final class DataProcess extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $from Source path for data extraction.
     *     Example : '1.resp.id' - Get 'id' from response of API call with id='1' Or every key at once, as the API
     *     takes them : an array, a DataProcess.
     * @param string|null $to Destination path for data placement.
     *     Example : 'body.orderId' - Set 'orderId' in request body
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $from = null,
        ?string $to = null,
        array $other = [],
    )
    {
        $this->first('from', $from);
        $this->put('to', $to);
        $this->more($other);
    }
}

/**
 * What `getToken` takes : who asks for a token.
 *
 *     new GetToken('api_user', 'its_password')
 */
final class GetToken extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $u Username. Or every key at once, as the API
     *     takes them : an array, a GetToken.
     * @param string|null $p Password.
     * @param string|null $name Name of token generator
     * @param string|null $refreshToken Refresh token for obtaining a new access token without
     *     re-authenticating.
     * @param int|null $expiresInSeconds Token expiration time in seconds. Used to get only AM user token.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $u = null,
        ?string $p = null,
        ?string $name = null,
        ?string $refreshToken = null,
        ?int $expiresInSeconds = null,
        array $other = [],
    )
    {
        $this->first('u', $u);
        $this->put('name', $name);
        $this->put('p', $p);
        $this->put('refresh_token', $refreshToken);
        $this->put('expiresInSeconds', $expiresInSeconds);
        $this->more($other);
    }
}

/**
 * What `executeQuery` takes : the instance, and the query of its database.
 *
 *     new ExecuteQuery('mongodb', 'SELECT COUNT(*) AS orders FROM inventory.orders')
 */
final class ExecuteQuery extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a ExecuteQuery.
     * @param mixed $query You can give SQL query for SQL based databases.
     *     PostgreSQL = { text: "SELECT * FROM tasks WHERE owner = $1", values: [owner] } keeps the values apart
     *     from the SQL.
     *     MongoDB = You can give object which will be passed in "command" function. ex:
     *     https://www.mongodb.com/docs/drivers/node/current/usage-examples/command/ Supported commands :
     *     https://www.mongodb.com/docs/v6.0/reference/command/ Required.
     * @param string|null $database Required on PostgreSQL and MongoDB.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        mixed $query = null,
        ?string $database = null,
        ?string $collection = null,
        array|AmObject|null $headers = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('query', $query);
        $this->put('headers', $headers);
        $this->more($other);
    }
}

/**
 * What `getTableMeta` takes : the table whose columns are asked for.
 *
 *     new GetTableMeta('mongodb', 'shop', 'products')
 */
final class GetTableMeta extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a GetTableMeta.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('table', $table);
        $this->put('noCycle', $noCycle);
        $this->put('skipHookRunning', $skipHookRunning);
        $this->more($other);
    }
}

/**
 * What `createIndexes` takes : the indexes to create.
 *
 *     new CreateIndexes()
 */
final class CreateIndexes extends AmParams
{
    /**
     * @param array<string, mixed>|AmParams|AmObject|null $keys Every key at once, as the API takes them : an
     *     array, a CreateIndexes.
     * @param list<IndexDefinition|array<string, mixed>>|null $indexes The indexes to create. Required.
     * @param bool|null $ifNotExists Default true : an index which exists already (same name, or same fields) is
     *     reported as EXISTS, not created twice.
     * @param bool|null $continueOnError Default true : a failed index does not stop the others, its result says
     *     FAILED. False : the first failure throws.
     * @param bool|null $skipUnindexable Default true : a field the database can not put in a plain index (TEXT,
     *     BLOB, JSON...) makes the index SKIPPED instead of FAILED.
     * @param string|null $source Who asks, for the index log : "MIGRATION_SCRIPT" from a migration script,
     *     "SYSTEM_API" when missing.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        array|AmParams|AmObject|null $keys = null,
        ?array $indexes = null,
        ?bool $ifNotExists = null,
        ?bool $continueOnError = null,
        ?bool $skipUnindexable = null,
        ?string $source = null,
        array $other = [],
    )
    {
        $this->first(null, $keys);
        $this->put('indexes', $indexes);
        $this->put('ifNotExists', $ifNotExists);
        $this->put('continueOnError', $continueOnError);
        $this->put('skipUnindexable', $skipUnindexable);
        $this->put('source', $source);
        $this->more($other);
    }
}

/**
 * An index of `createIndexes`, in the words every database understands.
 *
 *     new IndexDefinition('mongodb', 'shop', 'products')
 */
final class IndexDefinition extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a IndexDefinition.
     * @param string|null $database Database name. Required.
     * @param string|null $collection Table or collection. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection, for those who think in tables.
     * @param string|null $name Given to the index. When missing a deterministic one is built from the table and
     *     the fields.
     * @param list<IndexField|array<string, mixed>>|null $fields The columns of the index, in their order.
     *     Required.
     * @param bool|null $unique true : no two rows may hold the same values in the columns of the index.
     * @param array<string, mixed>|AmObject|null $where The rows the index holds, when it does not hold them all
     *     : columns with the values they have, joined by and. "One open operation per environment" is a unique
     *     index on the environment with { state: 'OPEN' }. Compared with $eq, $ne, $gt, $gte, $lt, $lte, $in and
     *     $exists ; null is a column without a value. MongoDB and PostgreSQL keep it for every index, MySQL and
     *     MariaDB for a unique one.
     * @param string|null $type Kind of index of the database : MySQL and MariaDB FULLTEXT or SPATIAL,
     *     PostgreSQL btree, hash, gist, gin, spgist or brin. A plain index when missing.
     * @param string|null $method MySQL and MariaDB only : BTREE or HASH.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?string $name = null,
        ?array $fields = null,
        ?bool $unique = null,
        array|AmObject|null $where = null,
        ?string $type = null,
        ?string $method = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('table', $table);
        $this->put('name', $name);
        $this->put('fields', $fields);
        $this->put('unique', $unique);
        $this->put('where', $where);
        $this->put('type', $type);
        $this->put('method', $method);
        $this->more($other);
    }
}

/**
 * A column of an index of `createIndexes`.
 *
 *     new IndexField('email')
 */
final class IndexField extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $name Column of a table, or field of a
     *     collection ("address.city" reaches into a document on MongoDB). Required. Or every key at once, as the
     *     API takes them : an array, a IndexField.
     * @param string|null $order ASC (when missing) or DESC ; HASHED and TEXT on MongoDB only.
     * @param bool|null $nullsFirst PostgreSQL only : NULLS FIRST instead of NULLS LAST.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $name = null,
        ?string $order = null,
        ?bool $nullsFirst = null,
        array $other = [],
    )
    {
        $this->first('name', $name);
        $this->put('order', $order);
        $this->put('nullsFirst', $nullsFirst);
        $this->more($other);
    }
}

/**
 * What `dropIndexes` takes : the table, and the names of its indexes to drop.
 *
 *     new DropIndexes('mongodb', 'shop', 'products')
 */
final class DropIndexes extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a DropIndexes.
     * @param string|null $database Database name. Required.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param list<string>|null $indexes Names of the indexes to drop. Required.
     * @param bool|null $ifExists Default true : a missing index is reported as NOT_FOUND.
     * @param bool|null $continueOnError Default true.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?array $indexes = null,
        ?bool $ifExists = null,
        ?bool $continueOnError = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('table', $table);
        $this->put('indexes', $indexes);
        $this->put('ifExists', $ifExists);
        $this->put('continueOnError', $continueOnError);
        $this->more($other);
    }
}

/**
 * What `getIndexes` takes : the table whose indexes are asked for.
 *
 *     new GetIndexes('mongodb', 'shop', 'products')
 */
final class GetIndexes extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a GetIndexes.
     * @param string|null $database Database name. Required.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('table', $table);
        $this->more($other);
    }
}

/**
 * What `applyRecordedChanges` takes : the changes the panel recorded into the migration script.
 *
 *     new ApplyRecordedChanges()
 */
final class ApplyRecordedChanges extends AmParams
{
    /**
     * @param array<string, mixed>|AmParams|AmObject|null $keys Every key at once, as the API takes them : an
     *     array, a ApplyRecordedChanges.
     * @param list<array<string, mixed>|AmObject>|null $changes The CHANGES list of the script, in order.
     *     Required.
     * @param bool|null $dryRun True : nothing runs, each change says whether it would (PENDING).
     * @param string|null $script The name of the script, kept in the log of this server.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        array|AmParams|AmObject|null $keys = null,
        ?array $changes = null,
        ?bool $dryRun = null,
        ?string $script = null,
        array $other = [],
    )
    {
        $this->first(null, $keys);
        $this->put('changes', $changes);
        $this->put('dryRun', $dryRun);
        $this->put('script', $script);
        $this->more($other);
    }
}

/**
 * What `getLock` takes : the name of the lock, and how it is taken.
 *
 *     new GetLock('…')
 */
final class GetLock extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $name The name of the lock : any text of up to
     *     256 characters, of your account only. Runs which ask for the same name share the lock, on every server.
     *     Required. Or every key at once, as the API takes them : an array, a GetLock.
     * @param int|float|null $ttlSeconds The lock frees itself this many seconds after it was taken (or kept
     *     longer), even when the code which holds it never releases it : a crash, a timeout, a server which went
     *     away. 60 by default ; fractions allowed, up to 30 days.
     * @param int|float|null $waitSeconds How long to wait for the lock while others hold it, in seconds : 0
     *     (the default) answers at once. A waiting call gets the lock as soon as it is released.
     * @param int|null $tries How many times to ask for the lock at most. Without waitSeconds : 1 by default ;
     *     with it, as many as the wait leaves room for.
     * @param int|null $retryDelayMs The pause between two tries, in milliseconds : 100 by default. A release
     *     wakes a waiting call at once, whatever the pause.
     * @param int|null $maxHolders How many runs may hold the lock at once : 1 by default (one at a time). With
     *     3, three runs work at once and the fourth waits : a limit of how many call a service together.
     * @param string|null $token The token of a lock you hold : getLock keeps that hold for ttlSeconds more,
     *     with the same token, and takes nothing else. A hold which ended is taken again when the lock is free.
     * @param bool|null $throwIfNotAcquired Throw an error when the lock was not taken, instead of answering
     *     acquired false.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $name = null,
        int|float|null $ttlSeconds = null,
        int|float|null $waitSeconds = null,
        ?int $tries = null,
        ?int $retryDelayMs = null,
        ?int $maxHolders = null,
        ?string $token = null,
        ?bool $throwIfNotAcquired = null,
        array $other = [],
    )
    {
        $this->first('name', $name);
        $this->put('ttlSeconds', $ttlSeconds);
        $this->put('waitSeconds', $waitSeconds);
        $this->put('tries', $tries);
        $this->put('retryDelayMs', $retryDelayMs);
        $this->put('maxHolders', $maxHolders);
        $this->put('token', $token);
        $this->put('throwIfNotAcquired', $throwIfNotAcquired);
        $this->more($other);
    }
}

/**
 * What `verifySignature` takes : the secret, what the caller signed, and the signature it sent.
 *
 *     new VerifySignature('…', '…')
 */
final class VerifySignature extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $secret The secret you share with the caller.
     *     An empty one is an error : it would let everybody in. Required. Or every key at once, as the API takes
     *     them : an array, a VerifySignature.
     * @param string|null $signature The signature as the caller sent it, in hex or in Base64. What stands
     *     before it (`sha256=`) is left out. Required.
     * @param string|null $payload What the caller signed : the body as it came, often with a time before it.
     *     Without it, `signature` is a shared key : compared with the secret itself.
     * @param string|null $payloadEncoding 'utf8' (the default), or 'base64' for a payload like `g.req.rawBody`.
     * @param string|null $algorithm The hash of the HMAC : 'sha256' by default.
     * @param mixed $timestamp When the caller signed it (seconds or milliseconds since 1970, or a date), for a
     *     signature which counts for a while only. Sign it with the payload, else anybody can change it.
     * @param int|null $toleranceSeconds With `timestamp` : how old a signature may be. 300 by default.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $secret = null,
        ?string $signature = null,
        ?string $payload = null,
        ?string $payloadEncoding = null,
        ?string $algorithm = null,
        mixed $timestamp = null,
        ?int $toleranceSeconds = null,
        array $other = [],
    )
    {
        $this->first('secret', $secret);
        $this->put('payload', $payload);
        $this->put('payloadEncoding', $payloadEncoding);
        $this->put('signature', $signature);
        $this->put('algorithm', $algorithm);
        $this->put('timestamp', $timestamp);
        $this->put('toleranceSeconds', $toleranceSeconds);
        $this->more($other);
    }
}

/**
 * What `isValidDataForTable` takes : the table, and the data its schema checks.
 *
 *     new IsValidDataForTable('mongodb', 'shop', 'products')
 */
final class IsValidDataForTable extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a IsValidDataForTable.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param mixed $data One object, or an array of objects : then one error list per object. Required.
     * @param string|null $sendingTo 'SAVE' (default) : the required fields must be there. 'UPDATE' : only the
     *     fields present are checked.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        mixed $data = null,
        ?string $sendingTo = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('table', $table);
        $this->put('noCycle', $noCycle);
        $this->put('skipHookRunning', $skipHookRunning);
        $this->put('data', $data);
        $this->put('sendingTo', $sendingTo);
        $this->more($other);
    }
}

/**
 * What `isValidDataForCustomAPI` takes : the custom API, and the data its schema checks.
 *
 *     new IsValidDataForCustomAPI('orders')
 */
final class IsValidDataForCustomAPI extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $name Name of the custom API. Required. Or
     *     every key at once, as the API takes them : an array, a IsValidDataForCustomAPI.
     * @param mixed $data The data to check. Required.
     * @param string|null $type 'BODY' : against the schema of the body of the API. 'QUERY_PARAMS' : against the
     *     schema of its query params. Required.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $name = null,
        mixed $data = null,
        ?string $type = null,
        array $other = [],
    )
    {
        $this->first('name', $name);
        $this->put('data', $data);
        $this->put('type', $type);
        $this->more($other);
    }
}

/**
 * What `isValidConnectionString` takes : the connection string to try, and the kind of its database.
 *
 *     new IsValidConnectionString('mongodb://localhost:27017', 'MONGO_DB')
 */
final class IsValidConnectionString extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $connectionString The connection string to try.
     *     Required. Or every key at once, as the API takes them : an array, a IsValidConnectionString.
     * @param string|null $instanceType The kind of its database : 'MONGO_DB', 'MYSQL_DB', 'MARIA_DB' or
     *     'POSTGRE_SQL_DB'. Required.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $connectionString = null,
        ?string $instanceType = null,
        array $other = [],
    )
    {
        $this->first('connectionString', $connectionString);
        $this->put('instanceType', $instanceType);
        $this->more($other);
    }
}

/**
 * One key `setKeys` writes.
 *
 *     new SetKey('captcha:42', '4821')
 */
final class SetKey extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $key The key. Required. Or every key at once,
     *     as the API takes them : an array, a SetKey.
     * @param string|null $value Its value, a text.
     * @param int|null $ttl The seconds before the key expires.
     * @param bool|null $nx true : the key is written only when it does not exist yet. Together with a ttl.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $key = null,
        ?string $value = null,
        ?int $ttl = null,
        ?bool $nx = null,
        array $other = [],
    )
    {
        $this->first('key', $key);
        $this->put('value', $value);
        $this->put('ttl', $ttl);
        $this->put('NX', $nx);
        $this->more($other);
    }
}

/**
 * What `resetCacheDB` takes : the table, the database or the instance whose cached answers are removed.
 *
 *     new ResetCacheDB('mongodb', 'shop', 'products')
 */
final class ResetCacheDB extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a ResetCacheDB.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array $other = [],
    )
    {
        $this->first('instance', $instance);
        $this->put('database', $database);
        $this->put('collection', $collection);
        $this->put('table', $table);
        $this->put('noCycle', $noCycle);
        $this->put('skipHookRunning', $skipHookRunning);
        $this->more($other);
    }
}

/**
 * What `runCustomApi` takes : the custom API, and the request it is run with.
 *
 *     new RunCustomApi('orders')
 */
final class RunCustomApi extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $name Name of the custom API. Required. Or
     *     every key at once, as the API takes them : an array, a RunCustomApi.
     * @param string|null $version Version of the API to run (`version` or `name` of the version). Default : the
     *     code the API serves now.
     * @param mixed $body The body of the request the API is run with.
     * @param mixed $query Its query parameters.
     * @param mixed $params Path parameters of the API.
     * @param array<string, mixed>|AmObject|null $headers Its headers.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $name = null,
        ?string $version = null,
        mixed $body = null,
        mixed $query = null,
        mixed $params = null,
        array|AmObject|null $headers = null,
        array $other = [],
    )
    {
        $this->first('name', $name);
        $this->put('version', $version);
        $this->put('body', $body);
        $this->put('query', $query);
        $this->put('params', $params);
        $this->put('headers', $headers);
        $this->more($other);
    }
}

/**
 * A mock written in the code of a test case, next to the small test (`mocks: [...]`) or added while it runs
 * (`g.sys.test.mock(...)`). It answers a `g.sys` call instead of the real API.
 *
 *     new Mock('db.getAll')
 */
final class Mock extends AmParams
{
    /**
     * @param string|array<string, mixed>|AmParams|AmObject|null $method The mocked call : the id of the API
     *     (`SCHEMA_GET_ALL`) or its name in code (`g.sys.db.getAll`, `db.getAll`). Required. Or every key at once,
     *     as the API takes them : an array, a Mock.
     * @param mixed $when When the mock applies : one entry per argument of the call, in order. An object
     *     matches an argument which has (at least) the same keys with the same values, at any depth, a string, a
     *     number or a boolean must be equal, a function is called with the argument and must return true. No `when`
     *     : the mock answers every call of the method.
     * @param mixed $returns The answer : a value, or a function called with the arguments of the call : what it
     *     returns is the answer, what it throws the failure of the call.
     * @param mixed $error The call fails with these errors instead, as the API would fail : a text (the
     *     message), an error `{ message, code }`, a list of errors, or `true`. An error without a `code` has 500.
     * @param int|null $times The mock answers this many calls, then the next mock (or the real API) answers. No
     *     `times` : every call.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function __construct(
        string|array|AmParams|AmObject|null $method = null,
        mixed $when = null,
        mixed $returns = null,
        mixed $error = null,
        ?int $times = null,
        array $other = [],
    )
    {
        $this->first('method', $method);
        $this->put('when', $when);
        $this->put('return', $returns);
        $this->put('error', $error);
        $this->put('times', $times);
        $this->more($other);
    }
}

// ───────────────────────────────────────── what the calls answer ─────────────────────────────────────────

/**
 * The whole answer of a call : whether it succeeded, its data or its errors, its status code.
 *
 * @template T
 * @property-read T $data What the API answers.
 * @property-read int|null $totalCount With getTotalCount : the rows the filter matches, before skip and limit.
 * @property-read string|null $encryptedData The answer encrypted, when the request asks for it
 *     (`x-am-get-encrypted-data`).
 * @property-read list<ResponseError> $errors The errors of the call : it failed.
 * @property-read list<mixed> $logs The lines the code of the API logged.
 * @property-read AmObject $meta How the call ran : the time it took, who ran its code.
 * @property-read list<mixed> $stackTraceErrors The stack traces of the errors, where the API gives them.
 * @property-read int $statusCode The HTTP status code of the answer.
 * @property-read bool $success Whether the call succeeded.
 * @property-read list<ResponseError> $warnings The warnings of the call : it succeeded, and has something to
 *     say.
 */
final class ApiResponse extends AmGiven
{
    protected const SHAPES = ['errors' => ResponseError::class, 'warnings' => ResponseError::class];

    /**
     * What the backend answered, as the whole answer of a call : `$read` reads its data.
     *
     * @param (callable(mixed): mixed)|null $read
     */
    public static function of(mixed $answered, ?callable $read = null): static
    {
        $whole = parent::of($answered);
        if ($read !== null) {
            $whole['data'] = $read($whole['data']);
        }
        return $whole;
    }
}

/**
 * Error or warning details returned in API responses.
 *
 * @property-read string|null $type Error type classification.
 * @property-read string|null $field Field name where the error occurred.
 * @property-read string|null $message Human-readable error message.
 * @property-read string|null $action Suggested action to resolve the error or issue.
 * @property-read mixed $value The actual value that caused the error.
 * @property-read int|null $code HTTP status code associated with this error.
 * @property-read string|null $systemMessage System-generated technical error message.
 * @property-read int|null $dataIndex Array index where error occurred (for batch operations).
 * @property-read mixed $stack Stack trace information (may be present for debugging).
 * @property-read list<string> $apiCallSequence Sequence of API calls leading to this error.
 */
final class ResponseError extends AmGiven
{
}

/**
 * What `updateMany` answers.
 *
 * @property-read int $updatedRowsCount When actual update operation happens, it has value greater than 0
 * @property-read list<AmObject> $updatedRows With `returnData: true` : the rows `find` matched, as they are
 *     after the update.
 */
final class UpdateManyResult extends AmGiven
{
}

/**
 * What `removeByQuery` answers : how many rows were removed, and with `returnData` the rows themselves.
 *
 * @property-read list<AmObject> $deletedRows With `returnData: true` : the removed rows, as they were.
 * @property-read int $deletedRowsCount How many rows were removed.
 * @property-read list<mixed> $ids With `returnData: true` : their primary keys.
 */
final class RemoveByQueryResult extends AmGiven
{
}

/**
 * What `callExternalApi` answers : the answer of the API it called.
 *
 * @property-read int $statusCode The HTTP status code the API answered with.
 * @property-read AmObject $headers The headers of its answer.
 * @property-read mixed $body The body of its answer, parsed when it is JSON. With `responseType` : its text,
 *     its Base64, or its bytes. `null` for a `download` which was saved.
 * @property-read bool|null $ok Whether the status says that the request went well : 200 to 299.
 * @property-read string|null $url The URL the answer came from, when redirects are followed (`followRedirects`,
 *     `download`).
 * @property-read bool|null $redirected Whether a redirect was followed on the way to the answer, when redirects
 *     are followed.
 * @property-read int|null $attempts How many times the request was sent, when `retry` is asked for.
 * @property-read AmObject $file The file the body of the answer was saved as (`download`).
 * @property-read ResponseError $error Why the call failed, for a call which may fail (`allowFailure`) : its
 *     `message`, and its `code` when it has one.
 */
final class ExternalApiResponse extends AmGiven
{
    protected const SHAPES = ['error' => ResponseError::class];
}

/**
 * Response structure for token generation API calls.
 *
 * @property-read string $token JWT authentication token.
 * @property-read string $refresh_token Refresh token for obtaining new access tokens.
 * @property-read int $expires_in Token expiration time.
 */
final class TokenResponse extends AmGiven
{
}

/**
 * A column of getTableMeta.
 *
 * @property-read string $name The column.
 * @property-read string|null $path Its path : 'address.city' for a nested MongoDB field.
 * @property-read mixed $type Its type ('Number', 'String'...), or the types seen in the sample on MongoDB.
 * @property-read int|null $count MongoDB : in how many of the sampled documents the field is.
 * @property-read bool|null $has_duplicates Whether a value appears twice in the sample.
 */
final class TableMetaField extends AmGiven
{
}

/**
 * What happened to one index of a createIndexes or dropIndexes call.
 *
 * @property-read string $instance Instance name.
 * @property-read string $database Database name.
 * @property-read string $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
 * @property-read string $name Name of the index.
 * @property-read list<string> $fields The columns of the index.
 * @property-read string $status CREATED, EXISTS, DROPPED, NOT_FOUND, SKIPPED or FAILED.
 * @property-read string|null $message The reason of a SKIPPED, the error of a FAILED, the name of the existing
 *     index of an EXISTS.
 */
final class IndexOperationResult extends AmGiven
{
}

/**
 * An index of a table or collection, the same shape on every database.
 *
 * @property-read string $name Name of the index.
 * @property-read AmObject $key field -> 1 (ascending), -1 (descending), or the kind of key on MongoDB
 *     ("hashed", "text").
 * @property-read bool $unique Whether no two rows may hold the same values in its columns.
 * @property-read string|null $method PostgreSQL : btree, hash, gin...
 */
final class IndexInfo extends AmGiven
{
}

/**
 * What became of a recorded change on this server.
 *
 * @property-read string $id The id of the change.
 * @property-read string $operation CREATE_TABLE, ALTER_TABLE...
 * @property-read string $summary What it does, in words.
 * @property-read string $instance Instance name.
 * @property-read string $database Database name.
 * @property-read string $table Same as collection.
 * @property-read string $status APPLIED (made by this run : new here, or made again because what it made was
 *     not there), ALREADY_APPLIED (nothing to do : there already), FAILED (see `message`), NOT_RUN (one before it
 *     failed) or PENDING (a dry run).
 * @property-read int $statements How many of its statements ran.
 * @property-read float $executionTimeMS How long it took.
 * @property-read string|null $message What failed ; what was made again, or found there already.
 */
final class RecordedChangeResult extends AmGiven
{
}

/**
 * What `getLock` answers : whether the code holds the lock, and the token which says so.
 *
 * @property-read bool $acquired Whether your code holds the lock now.
 * @property-read string $name The name of the lock.
 * @property-read string $token What says that your code holds the lock : give it to releaseLock, or to getLock
 *     to keep the lock longer. Empty when the lock was not taken.
 * @property-read int $expiresAt When the hold ends, in milliseconds since 1970. When the lock was not taken :
 *     when the first hold of the others ends.
 * @property-read float $ttlSeconds How long the lock is held, in seconds.
 * @property-read int $holders How many hold the lock now, your code among them when it took it.
 * @property-read int $maxHolders How many may hold it at once.
 * @property-read int $tries How many times it was asked for.
 * @property-read int $waitedMs How long the call waited for it, in milliseconds.
 */
final class Lock extends AmGiven
{
}

/**
 * What `emitEvent` answers : the event, with what each of its listeners returned.
 *
 * @property-read string $name Name of the event.
 * @property-read mixed $eventData What the event carries : the `g.req.eventData` of its listeners.
 * @property-read list<string> $executeListeners The listeners which were asked for. Every listener of the event
 *     ran when it is missing.
 * @property-read list<AmObject> $outputArr What each listener returned.
 * @property-read AmObject $executedEvents The events this one was emitted from : an event does not start itself
 *     again.
 */
final class EmittedEvent extends AmGiven
{
}

/**
 * What a check answers : whether it passed, and why it did not.
 *
 * @property-read bool $success Whether the check passed.
 * @property-read bool $data The same, as the data of the answer.
 * @property-read mixed $error Why it did not pass.
 */
final class Checked extends AmGiven
{
}

/**
 * The whole answer of a custom API a test runs.
 *
 * @property-read mixed $data What the API returned.
 * @property-read int|null $statusCode The status code its code set.
 * @property-read AmObject $headers The headers its code set.
 * @property-read list<string> $logs The lines its code logged.
 * @property-read list<mixed> $warnings The warnings its code added.
 * @property-read mixed $shared What its code left in `g.res.shared`.
 */
final class RunCustomApiResponse extends AmGiven
{
}

/**
 * One call a mock answered, see `g.sys.test.calls()`.
 *
 * @property-read string $method Id of the API, e.g. `SCHEMA_GET_ALL`.
 * @property-read string $name Its name in code, e.g. `g.sys.db.getAll`.
 * @property-read list<mixed> $args The arguments of the call.
 */
final class MockCall extends AmGiven
{
}

// ───────────────────────────────────────── the request and the answer ─────────────────────────────────────────

/**
 * Request context object containing all incoming request data.
 *
 * @property AmObject $headers The request headers, names in lower case. A pre hook can change them for the rest
 *     of the call.
 * @property AmObject $params The path parameters : instanceName, database, collection, id, primaryKey...
 * @property AmObject $query The query parameters as an object. For the APIs of a table they are parsed already
 *     (find, select, sort, skip, limit, deep...), and a pre hook can change them : that is how row level security
 *     is done.
 * @property AmObject $body The request body. A pre hook can change it.
 * @property mixed $eventData The data of the event, in an event listener.
 * @property AmObject $auth The opened tokens of the call : the API user, the person of a DB token generator,
 *     Google, AWS, Azure...
 * @property AmObject $reqInfo Which API runs : its url, category, method, id and name.
 * @property AmObject $scheduler In a scheduler : this run among the runs of the same moment. A scheduler which
 *     runs on every server (or in every runner) starts several runs at once : `worker` and `workers` give each its
 *     share of the work. Not there in other code.
 * @property bool $isApiRequestFromUser Indicates whether the request originates from an actual end user. Will
 *     be `true` for direct user requests, `false` for internal code execution (e.g., custom API calls, AM UI
 *     operations).
 * @property string|null $rawBody The body as it came, in Base64 : only for a custom API whose settings say
 *     `keepRawBody: true`.
 */
final class AmRequest extends AmContext
{
}

/**
 * Response context object for configuring API response data.
 *
 * @property int|null $statusCode HTTP status code of the response, `201` or any other code (409...). Set by
 *     your code, it wins over the one of the API.
 *     Example : 200, 401, 500
 * @property string|null $contentType Content-Type of the response : `text/html`, or any other type
 *     ('text/csv'...) for a text output.
 *     Default : 'application/json'
 * @property mixed $output Response data that will be sent to the client. This is the main payload of the API
 *     response.
 * @property AmObject $shared An object which travels with this request : what a pre hook puts in it, the API
 *     and the post hooks read.
 * @property list<ResponseError> $errors Array of error objects to be returned to the client. Populated when
 *     validation or processing errors occur.
 * @property list<ResponseError> $warnings Array of warning objects to be returned to the client. Populated for
 *     non-critical issues that don't prevent operation completion.
 * @property AmObject $headers Custom HTTP headers to include in the response.
 */
final class AmResponse extends AmContext
{
}

// ───────────────────────────────────────── the calls ─────────────────────────────────────────

/**
 * `$g->sys->db` : The schema APIs of your tables : getAll, getById, query, saveSingleOrMultiple, masterSave,
 * updateById, updateMany, replaceById, removeById, removeByQuery, aggregate, count, distinct... `db.gen` : the same
 * without schema.
 */
final class AmDb extends AmPart
{
    protected const PATH = '$g->sys->db';

    /**
     * The same calls on the generated APIs : getAllGen, queryGen... without schema, `find` compares the values as
     * you send them.
     */
    public readonly AmGen $gen;

    /** The same calls, each with its whole answer : `success`, `statusCode`, `data`, `errors`… */
    public readonly AmDbFull $full;

    public function __construct(AmLink $link)
    {
        parent::__construct($link);
        $this->gen = new AmGen($link);
        $this->full = new AmDbFull($link);
    }

    /**
     * Rows of a table : the get all schema API. With find, sort, skip, limit, select, deep, getTotalCount.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a GetAll.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $find The filter : a value per column, MongoDB operators ($gte,
     *     $in, $or...), dotted keys for related tables.
     * @param int|null $skip Rows to leave out first.
     * @param int|null $limit At most this many rows.
     * @param mixed $sort "-last_update,first_name" (- for descending), or `{ last_update: -1 }`.
     * @param mixed $select "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
     * @param mixed $deep Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col:
     *     'customers' }]`.
     * @param bool|null $getTotalCount true : the full response holds `totalCount`, the rows `find` matches
     *     before skip and limit.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<AmObject>
     */
    public function getAll(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        ?int $skip = null,
        ?int $limit = null,
        mixed $sort = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $getTotalCount = null,
        array $other = [],
    ): array
    {
        $asked = new GetAll(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $skip, $limit,
            $sort, $select, $deep, $getTotalCount, $other,
        );
        return am_rows($this->link->call('db.getAll', [$asked]));
    }

    /**
     * Rows of a table one by one, without holding them all in memory : `$each` gets each row as it is read. Ends
     * when every row was given ; the errors of the API are its errors.
     *
     * @param GetAll|array<string, mixed>|AmObject $query What is asked : a GetAll, or its keys as the API takes
     *     them.
     * @param callable(AmObject): mixed $each The function each row goes to as it arrives. What it throws ends
     *     the call.
     */
    public function getAllByStream(GetAll|array|AmObject $query, callable $each): void
    {
        $this->link->stream('db.getAllByStream', $query, $each);
    }

    /**
     * One row by its primary key, or by the column named in `primaryKey`. `null` when there is none.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a GetById.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param mixed $id Value of the primary key, or of the column `primaryKey`. Required.
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param string|null $primaryKey Another column to find the row by.
     * @param mixed $select "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
     * @param mixed $deep Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col:
     *     'customers' }]`.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return AmObject|null
     */
    public function getById(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?string $primaryKey = null,
        mixed $select = null,
        mixed $deep = null,
        array $other = [],
    ): ?AmObject
    {
        $asked = new GetById(
            $instance, $database, $collection, $id, $table, $noCycle, $skipHookRunning, $headers, $primaryKey,
            $select, $deep, $other,
        );
        return am_row($this->link->call('db.getById', [$asked]));
    }

    /**
     * Inserts one row (an object in `saveData`) or several (an array). The schema checks, converts and completes
     * the values first (ids, defaults, encryption...) ; an error refuses the whole call. Returns the saved row, or
     * the saved rows for an array. With `returnData: false` it returns `{ savedRowsCount }` only, and does not read
     * the rows back.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Save.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param mixed $saveData The row to save (an object), or the rows (an array).
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param bool|null $skipConcurrencyControl Default true, if true, it will allow update by id & replace by
     *     id & master save without version field and it will not throw error when version is different.
     * @param bool|null $returnData Default true : the saved rows are returned. false : only `{ savedRowsCount
     *     }`, and the rows are not read back.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return AmSaved
     */
    public function saveSingleOrMultiple(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $saveData = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?bool $skipConcurrencyControl = null,
        ?bool $returnData = null,
        array $other = [],
    ): AmSaved
    {
        $asked = new Save(
            $instance, $database, $collection, $saveData, $table, $noCycle, $skipHookRunning, $headers,
            $skipConcurrencyControl, $returnData, $other,
        );
        return new AmSaved($this->link->call('db.saveSingleOrMultiple', [$asked]));
    }

    /**
     * Saves a tree of related rows in one call : each object is inserted, or updated when it has its primary key ;
     * nested objects go to their own tables (the relations of the schema) and arrays fill one-to-many relations. A
     * failure reverts everything. Returns the saved row, or rows for an array, with the ids of the nested rows.
     * With `returnData: false` it returns `{ savedRowsCount }` only.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Save.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param mixed $saveData The row to save (an object), or the rows (an array).
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param bool|null $skipConcurrencyControl Default true, if true, it will allow update by id & replace by
     *     id & master save without version field and it will not throw error when version is different.
     * @param bool|null $returnData Default true : the saved rows are returned. false : only `{ savedRowsCount
     *     }`, and the rows are not read back.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return AmSaved
     */
    public function masterSave(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $saveData = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?bool $skipConcurrencyControl = null,
        ?bool $returnData = null,
        array $other = [],
    ): AmSaved
    {
        $asked = new Save(
            $instance, $database, $collection, $saveData, $table, $noCycle, $skipHookRunning, $headers,
            $skipConcurrencyControl, $returnData, $other,
        );
        return new AmSaved($this->link->call('db.masterSave', [$asked]));
    }

    /**
     * MongoDB : changes array fields of every row `find` matches, one operation after the other : push, addToSet,
     * pull, pullAll, pop, set. Returns one entry per operation : the rows `find` matches, with `_id` and the
     * changed field.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a ArrayOperations.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $find The rows to change. Required.
     * @param mixed $select The fields of the rows to answer with. Not sent by g.sys.db.arrayOperations : its
     *     rows hold `_id` and the changed field.
     * @param list<ArrayOperation|array<string, mixed>>|null $operations Run one after the other, each on every
     *     row `find` matches. Required.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<list<AmObject>>
     */
    public function arrayOperations(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        mixed $select = null,
        ?array $operations = null,
        array $other = [],
    ): array
    {
        $asked = new ArrayOperations(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $select,
            $operations, $other,
        );
        $answered = $this->link->call('db.arrayOperations', [$asked]);
        return am_listed($answered, am_rows(...));
    }

    /**
     * Updates the row with this `id` : only the columns of `updateData` change. Returns the row after the change
     * (`returnDocument: 'before'` : as it was), `null` when there is no such row (`throwErrorIfRecordNotFound` : a
     * 404).
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a UpdateById.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param mixed $id Value of the primary key, or of the column `primaryKey`.
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $updateData The columns to change (update by id), or the whole
     *     new row (replace by id).
     * @param string|null $primaryKey Another column to find the row by.
     * @param bool|null $upsert true : inserts the row when there is none with this id.
     * @param string|null $returnDocument 'before' : answer with the row as it was before the change. 'after' by
     *     default.
     * @param mixed $select "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
     * @param mixed $deep Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col:
     *     'customers' }]`.
     * @param bool|null $throwErrorIfRecordNotFound System will throw when record not found for the operation
     * @param bool|null $skipConcurrencyControl Default true, if true, it will allow update by id & replace by
     *     id & master save without version field and it will not throw error when version is different.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return AmObject|null
     */
    public function updateById(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $updateData = null,
        ?string $primaryKey = null,
        ?bool $upsert = null,
        ?string $returnDocument = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $throwErrorIfRecordNotFound = null,
        ?bool $skipConcurrencyControl = null,
        array $other = [],
    ): ?AmObject
    {
        $asked = new UpdateById(
            $instance, $database, $collection, $id, $table, $noCycle, $skipHookRunning, $headers, $updateData,
            $primaryKey, $upsert, $returnDocument, $select, $deep, $throwErrorIfRecordNotFound,
            $skipConcurrencyControl, $other,
        );
        return am_row($this->link->call('db.updateById', [$asked]));
    }

    /**
     * Updates the columns of `updateData` in every row `find` matches. Returns `{ updatedRowsCount }`, the rows the
     * database really changed. With `returnData: true` it returns `updatedRows` too : the rows `find` matched, as
     * they are after the update.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a UpdateMany.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $find The rows to change. `{}` : every row. Required.
     * @param mixed $updateData The columns to change, with their new values. Required.
     * @param bool|null $returnData Default false. true : `updatedRows` is returned too, the rows `find` matched
     *     as they are after the update.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return UpdateManyResult
     */
    public function updateMany(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        mixed $updateData = null,
        ?bool $returnData = null,
        array $other = [],
    ): UpdateManyResult
    {
        $asked = new UpdateMany(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $updateData,
            $returnData, $other,
        );
        return UpdateManyResult::of($this->link->call('db.updateMany', [$asked]));
    }

    /**
     * Replaces the whole row with this `id` by `updateData`. Returns the new row, `null` when there is no such row.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a UpdateById.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param mixed $id Value of the primary key, or of the column `primaryKey`.
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $updateData The columns to change (update by id), or the whole
     *     new row (replace by id).
     * @param string|null $primaryKey Another column to find the row by.
     * @param bool|null $upsert true : inserts the row when there is none with this id.
     * @param string|null $returnDocument 'before' : answer with the row as it was before the change. 'after' by
     *     default.
     * @param mixed $select "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
     * @param mixed $deep Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col:
     *     'customers' }]`.
     * @param bool|null $throwErrorIfRecordNotFound System will throw when record not found for the operation
     * @param bool|null $skipConcurrencyControl Default true, if true, it will allow update by id & replace by
     *     id & master save without version field and it will not throw error when version is different.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return AmObject|null
     */
    public function replaceById(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $updateData = null,
        ?string $primaryKey = null,
        ?bool $upsert = null,
        ?string $returnDocument = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $throwErrorIfRecordNotFound = null,
        ?bool $skipConcurrencyControl = null,
        array $other = [],
    ): ?AmObject
    {
        $asked = new UpdateById(
            $instance, $database, $collection, $id, $table, $noCycle, $skipHookRunning, $headers, $updateData,
            $primaryKey, $upsert, $returnDocument, $select, $deep, $throwErrorIfRecordNotFound,
            $skipConcurrencyControl, $other,
        );
        return am_row($this->link->call('db.replaceById', [$asked]));
    }

    /**
     * Removes the row with this `id`. Returns the removed row, `null` when there was none.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a RemoveById.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param mixed $id Value of the primary key, or of the column `primaryKey`.
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param string|null $primaryKey Another column to find the row by.
     * @param mixed $select "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
     * @param mixed $deep Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col:
     *     'customers' }]`.
     * @param bool|null $throwErrorIfRecordNotFound System will throw when record not found for the operation
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return AmObject|null
     */
    public function removeById(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?string $primaryKey = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $throwErrorIfRecordNotFound = null,
        array $other = [],
    ): ?AmObject
    {
        $asked = new RemoveById(
            $instance, $database, $collection, $id, $table, $noCycle, $skipHookRunning, $headers, $primaryKey,
            $select, $deep, $throwErrorIfRecordNotFound, $other,
        );
        return am_row($this->link->call('db.removeById', [$asked]));
    }

    /**
     * Removes every row `find` matches. Without `find`, or with `{}`, every row of the table goes. Returns `{
     * deletedRowsCount }`. With `returnData: true` it returns `{ deletedRows, deletedRowsCount, ids }` : the rows
     * are read before they go, as they were.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a RemoveByQuery.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $find The rows to remove. Without it, or with `{}`, every row
     *     of the table.
     * @param bool|null $returnData Default false : only `deletedRowsCount` is returned. true : `deletedRows`
     *     and `ids` too, the rows read before they go.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return RemoveByQueryResult
     */
    public function removeByQuery(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        ?bool $returnData = null,
        array $other = [],
    ): RemoveByQueryResult
    {
        $asked = new RemoveByQuery(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $returnData,
            $other,
        );
        return RemoveByQueryResult::of($this->link->call('db.removeByQuery', [$asked]));
    }

    /**
     * Rows matching `find` : the query schema API, with sort, skip, limit, select, deep, groupBy (SQL),
     * getTotalCount. `find` takes the MongoDB operators on every database, and dotted keys reach columns of related
     * tables.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Query.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $find The filter : a value per column, MongoDB operators ($gte,
     *     $in, $or...), dotted keys for related tables.
     * @param mixed $sort "-last_update,first_name" (- for descending), or `{ last_update: -1 }`.
     * @param int|null $skip Rows to leave out first.
     * @param int|null $limit At most this many rows.
     * @param mixed $select "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
     * @param mixed $deep Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col:
     *     'customers' }]`.
     * @param mixed $groupBy SQL databases : the columns the rows are grouped by.
     * @param bool|null $getTotalCount true : the full response holds `totalCount`, the rows `find` matches
     *     before skip and limit.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<AmObject>
     */
    public function query(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        mixed $sort = null,
        ?int $skip = null,
        ?int $limit = null,
        mixed $select = null,
        mixed $deep = null,
        mixed $groupBy = null,
        ?bool $getTotalCount = null,
        array $other = [],
    ): array
    {
        $asked = new Query(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $sort, $skip,
            $limit, $select, $deep, $groupBy, $getTotalCount, $other,
        );
        return am_rows($this->link->call('db.query', [$asked]));
    }

    /**
     * Like query, the rows given one by one to `$each`, without holding them all in memory. Ends when every row was
     * given ; the errors of the API are its errors.
     *
     * @param Query|array<string, mixed>|AmObject $query What is asked : a Query, or its keys as the API takes
     *     them.
     * @param callable(AmObject): mixed $each The function each row goes to as it arrives. What it throws ends
     *     the call.
     */
    public function queryByStream(Query|array|AmObject $query, callable $each): void
    {
        $this->link->stream('db.queryByStream', $query, $each);
    }

    /**
     * MongoDB : runs the aggregation pipeline `aggregateQuery` (an array of stages). Returns the documents of the
     * last stage.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Aggregate.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param list<array<string, mixed>|AmObject>|null $aggregateQuery The pipeline, an array of stages : `[{
     *     $match: { ... } }, { $group: { ... } }]`.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<AmObject>
     */
    public function aggregate(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?array $aggregateQuery = null,
        array $other = [],
    ): array
    {
        $asked = new Aggregate(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $aggregateQuery,
            $other,
        );
        return am_rows($this->link->call('db.aggregate', [$asked]));
    }

    /**
     * Counts the rows `find` matches. Without `find`, or with `{}`, the rows of the whole table.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Count.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $find The rows to count. Without it, the whole table.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return int
     */
    public function count(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        array $other = [],
    ): int
    {
        $asked = new Count(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $other,
        );
        return am_whole($this->link->call('db.count', [$asked]));
    }

    /**
     * The distinct values of a column, or the distinct combinations of several ("first_name,pincode"), sorted : an
     * array of objects, `[{ pincode: 382345 }, { pincode: 382346 }]`. With a filter : distinctQuery.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Distinct.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $distinctField The column, or the columns of a combination : "first_name,pincode".
     *     Required.
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param mixed $order 'asc' (default) or 'desc', one per column : "asc,desc". Also 1 / -1, true / false.
     * @param array<string, mixed>|AmObject|null $find The rows to look at (distinctQuery).
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<AmObject>
     */
    public function distinct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $distinctField = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        mixed $order = null,
        array|AmObject|null $find = null,
        array $other = [],
    ): array
    {
        $asked = new Distinct(
            $instance, $database, $collection, $distinctField, $table, $noCycle, $skipHookRunning, $headers, $order,
            $find, $other,
        );
        return am_rows($this->link->call('db.distinct', [$asked]));
    }

    /**
     * distinct with a `find` : the distinct values of the column(s) among the rows `find` matches.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Distinct.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $distinctField The column, or the columns of a combination : "first_name,pincode".
     *     Required.
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param mixed $order 'asc' (default) or 'desc', one per column : "asc,desc". Also 1 / -1, true / false.
     * @param array<string, mixed>|AmObject|null $find The rows to look at (distinctQuery).
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<AmObject>
     */
    public function distinctQuery(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $distinctField = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        mixed $order = null,
        array|AmObject|null $find = null,
        array $other = [],
    ): array
    {
        $asked = new Distinct(
            $instance, $database, $collection, $distinctField, $table, $noCycle, $skipHookRunning, $headers, $order,
            $find, $other,
        );
        return am_rows($this->link->call('db.distinctQuery', [$asked]));
    }
}

/** `$g->sys->db->full` : the calls of `$g->sys->db`, each with its whole answer (`ApiResponse`). */
final class AmDbFull extends AmPart
{
    protected const PATH = '$g->sys->db->full';

    /**
     * `getAll`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in it
     * : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param array<string, mixed>|AmObject|null $find
     * @param int|null $skip
     * @param int|null $limit
     * @param mixed $sort
     * @param mixed $select
     * @param mixed $deep
     * @param bool|null $getTotalCount
     * @param array<string, mixed> $other
     * @return ApiResponse<list<AmObject>>
     */
    public function getAll(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        ?int $skip = null,
        ?int $limit = null,
        mixed $sort = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $getTotalCount = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new GetAll(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $skip, $limit,
            $sort, $select, $deep, $getTotalCount, $other,
        );
        return ApiResponse::of($this->link->call('db.getAll', [$asked, AM_FULL]), am_rows(...));
    }

    /**
     * `getById`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in it
     * : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param mixed $id
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param string|null $primaryKey
     * @param mixed $select
     * @param mixed $deep
     * @param array<string, mixed> $other
     * @return ApiResponse<AmObject|null>
     */
    public function getById(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?string $primaryKey = null,
        mixed $select = null,
        mixed $deep = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new GetById(
            $instance, $database, $collection, $id, $table, $noCycle, $skipHookRunning, $headers, $primaryKey,
            $select, $deep, $other,
        );
        return ApiResponse::of($this->link->call('db.getById', [$asked, AM_FULL]), am_row(...));
    }

    /**
     * `saveSingleOrMultiple`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the
     * API are in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param mixed $saveData
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param bool|null $skipConcurrencyControl
     * @param bool|null $returnData
     * @param array<string, mixed> $other
     * @return ApiResponse<AmSaved>
     */
    public function saveSingleOrMultiple(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $saveData = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?bool $skipConcurrencyControl = null,
        ?bool $returnData = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new Save(
            $instance, $database, $collection, $saveData, $table, $noCycle, $skipHookRunning, $headers,
            $skipConcurrencyControl, $returnData, $other,
        );
        return ApiResponse::of($this->link->call('db.saveSingleOrMultiple', [$asked, AM_FULL]), static fn ($saved) => new AmSaved($saved));
    }

    /**
     * `masterSave`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in
     * it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param mixed $saveData
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param bool|null $skipConcurrencyControl
     * @param bool|null $returnData
     * @param array<string, mixed> $other
     * @return ApiResponse<AmSaved>
     */
    public function masterSave(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $saveData = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?bool $skipConcurrencyControl = null,
        ?bool $returnData = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new Save(
            $instance, $database, $collection, $saveData, $table, $noCycle, $skipHookRunning, $headers,
            $skipConcurrencyControl, $returnData, $other,
        );
        return ApiResponse::of($this->link->call('db.masterSave', [$asked, AM_FULL]), static fn ($saved) => new AmSaved($saved));
    }

    /**
     * `arrayOperations`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API
     * are in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param array<string, mixed>|AmObject|null $find
     * @param mixed $select
     * @param list<ArrayOperation|array<string, mixed>>|null $operations
     * @param array<string, mixed> $other
     * @return ApiResponse<list<list<AmObject>>>
     */
    public function arrayOperations(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        mixed $select = null,
        ?array $operations = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new ArrayOperations(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $select,
            $operations, $other,
        );
        $answered = $this->link->call('db.arrayOperations', [$asked, AM_FULL]);
        return ApiResponse::of($answered, static fn ($items) => am_listed($items, am_rows(...)));
    }

    /**
     * `updateById`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in
     * it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param mixed $id
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param array<string, mixed>|AmObject|null $updateData
     * @param string|null $primaryKey
     * @param bool|null $upsert
     * @param string|null $returnDocument
     * @param mixed $select
     * @param mixed $deep
     * @param bool|null $throwErrorIfRecordNotFound
     * @param bool|null $skipConcurrencyControl
     * @param array<string, mixed> $other
     * @return ApiResponse<AmObject|null>
     */
    public function updateById(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $updateData = null,
        ?string $primaryKey = null,
        ?bool $upsert = null,
        ?string $returnDocument = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $throwErrorIfRecordNotFound = null,
        ?bool $skipConcurrencyControl = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new UpdateById(
            $instance, $database, $collection, $id, $table, $noCycle, $skipHookRunning, $headers, $updateData,
            $primaryKey, $upsert, $returnDocument, $select, $deep, $throwErrorIfRecordNotFound,
            $skipConcurrencyControl, $other,
        );
        return ApiResponse::of($this->link->call('db.updateById', [$asked, AM_FULL]), am_row(...));
    }

    /**
     * `updateMany`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in
     * it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param array<string, mixed>|AmObject|null $find
     * @param mixed $updateData
     * @param bool|null $returnData
     * @param array<string, mixed> $other
     * @return ApiResponse<UpdateManyResult>
     */
    public function updateMany(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        mixed $updateData = null,
        ?bool $returnData = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new UpdateMany(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $updateData,
            $returnData, $other,
        );
        return ApiResponse::of($this->link->call('db.updateMany', [$asked, AM_FULL]), UpdateManyResult::of(...));
    }

    /**
     * `replaceById`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param mixed $id
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param array<string, mixed>|AmObject|null $updateData
     * @param string|null $primaryKey
     * @param bool|null $upsert
     * @param string|null $returnDocument
     * @param mixed $select
     * @param mixed $deep
     * @param bool|null $throwErrorIfRecordNotFound
     * @param bool|null $skipConcurrencyControl
     * @param array<string, mixed> $other
     * @return ApiResponse<AmObject|null>
     */
    public function replaceById(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $updateData = null,
        ?string $primaryKey = null,
        ?bool $upsert = null,
        ?string $returnDocument = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $throwErrorIfRecordNotFound = null,
        ?bool $skipConcurrencyControl = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new UpdateById(
            $instance, $database, $collection, $id, $table, $noCycle, $skipHookRunning, $headers, $updateData,
            $primaryKey, $upsert, $returnDocument, $select, $deep, $throwErrorIfRecordNotFound,
            $skipConcurrencyControl, $other,
        );
        return ApiResponse::of($this->link->call('db.replaceById', [$asked, AM_FULL]), am_row(...));
    }

    /**
     * `removeById`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in
     * it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param mixed $id
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param string|null $primaryKey
     * @param mixed $select
     * @param mixed $deep
     * @param bool|null $throwErrorIfRecordNotFound
     * @param array<string, mixed> $other
     * @return ApiResponse<AmObject|null>
     */
    public function removeById(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?string $primaryKey = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $throwErrorIfRecordNotFound = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new RemoveById(
            $instance, $database, $collection, $id, $table, $noCycle, $skipHookRunning, $headers, $primaryKey,
            $select, $deep, $throwErrorIfRecordNotFound, $other,
        );
        return ApiResponse::of($this->link->call('db.removeById', [$asked, AM_FULL]), am_row(...));
    }

    /**
     * `removeByQuery`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param array<string, mixed>|AmObject|null $find
     * @param bool|null $returnData
     * @param array<string, mixed> $other
     * @return ApiResponse<RemoveByQueryResult>
     */
    public function removeByQuery(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        ?bool $returnData = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new RemoveByQuery(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $returnData,
            $other,
        );
        return ApiResponse::of($this->link->call('db.removeByQuery', [$asked, AM_FULL]), RemoveByQueryResult::of(...));
    }

    /**
     * `query`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in it :
     * they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param array<string, mixed>|AmObject|null $find
     * @param mixed $sort
     * @param int|null $skip
     * @param int|null $limit
     * @param mixed $select
     * @param mixed $deep
     * @param mixed $groupBy
     * @param bool|null $getTotalCount
     * @param array<string, mixed> $other
     * @return ApiResponse<list<AmObject>>
     */
    public function query(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        mixed $sort = null,
        ?int $skip = null,
        ?int $limit = null,
        mixed $select = null,
        mixed $deep = null,
        mixed $groupBy = null,
        ?bool $getTotalCount = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new Query(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $sort, $skip,
            $limit, $select, $deep, $groupBy, $getTotalCount, $other,
        );
        return ApiResponse::of($this->link->call('db.query', [$asked, AM_FULL]), am_rows(...));
    }

    /**
     * `aggregate`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in
     * it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param list<array<string, mixed>|AmObject>|null $aggregateQuery
     * @param array<string, mixed> $other
     * @return ApiResponse<list<AmObject>>
     */
    public function aggregate(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?array $aggregateQuery = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new Aggregate(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $aggregateQuery,
            $other,
        );
        return ApiResponse::of($this->link->call('db.aggregate', [$asked, AM_FULL]), am_rows(...));
    }

    /**
     * `count`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in it :
     * they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param array<string, mixed>|AmObject|null $find
     * @param array<string, mixed> $other
     * @return ApiResponse<int>
     */
    public function count(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new Count(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $other,
        );
        return ApiResponse::of($this->link->call('db.count', [$asked, AM_FULL]), am_whole(...));
    }

    /**
     * `distinct`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in
     * it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $distinctField
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param mixed $order
     * @param array<string, mixed>|AmObject|null $find
     * @param array<string, mixed> $other
     * @return ApiResponse<list<AmObject>>
     */
    public function distinct(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $distinctField = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        mixed $order = null,
        array|AmObject|null $find = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new Distinct(
            $instance, $database, $collection, $distinctField, $table, $noCycle, $skipHookRunning, $headers, $order,
            $find, $other,
        );
        return ApiResponse::of($this->link->call('db.distinct', [$asked, AM_FULL]), am_rows(...));
    }

    /**
     * `distinctQuery`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $distinctField
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param mixed $order
     * @param array<string, mixed>|AmObject|null $find
     * @param array<string, mixed> $other
     * @return ApiResponse<list<AmObject>>
     */
    public function distinctQuery(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $distinctField = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        mixed $order = null,
        array|AmObject|null $find = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new Distinct(
            $instance, $database, $collection, $distinctField, $table, $noCycle, $skipHookRunning, $headers, $order,
            $find, $other,
        );
        return ApiResponse::of($this->link->call('db.distinctQuery', [$asked, AM_FULL]), am_rows(...));
    }
}

/**
 * `$g->sys->db->gen` : The same calls on the generated APIs : getAllGen, queryGen... without schema, `find`
 * compares the values as you send them.
 */
final class AmGen extends AmPart
{
    protected const PATH = '$g->sys->db->gen';

    /** The same calls, each with its whole answer : `success`, `statusCode`, `data`, `errors`… */
    public readonly AmGenFull $full;

    public function __construct(AmLink $link)
    {
        parent::__construct($link);
        $this->full = new AmGenFull($link);
    }

    /**
     * getAll without schema : rows of a table, with find, sort, skip, limit, select, deep, getTotalCount.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a GetAll.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $find The filter : a value per column, MongoDB operators ($gte,
     *     $in, $or...), dotted keys for related tables.
     * @param int|null $skip Rows to leave out first.
     * @param int|null $limit At most this many rows.
     * @param mixed $sort "-last_update,first_name" (- for descending), or `{ last_update: -1 }`.
     * @param mixed $select "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
     * @param mixed $deep Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col:
     *     'customers' }]`.
     * @param bool|null $getTotalCount true : the full response holds `totalCount`, the rows `find` matches
     *     before skip and limit.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<AmObject>
     */
    public function getAllGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        ?int $skip = null,
        ?int $limit = null,
        mixed $sort = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $getTotalCount = null,
        array $other = [],
    ): array
    {
        $asked = new GetAll(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $skip, $limit,
            $sort, $select, $deep, $getTotalCount, $other,
        );
        return am_rows($this->link->call('db.gen.getAllGen', [$asked]));
    }

    /**
     * getAllByStream without schema : the rows given one by one to `$each`.
     *
     * @param GetAll|array<string, mixed>|AmObject $query What is asked : a GetAll, or its keys as the API takes
     *     them.
     * @param callable(AmObject): mixed $each The function each row goes to as it arrives. What it throws ends
     *     the call.
     */
    public function getAllByStreamGen(GetAll|array|AmObject $query, callable $each): void
    {
        $this->link->stream('db.gen.getAllByStreamGen', $query, $each);
    }

    /**
     * getById without schema : one row by its primary key, `null` when there is none.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a GetById.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param mixed $id Value of the primary key, or of the column `primaryKey`. Required.
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param string|null $primaryKey Another column to find the row by.
     * @param mixed $select "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
     * @param mixed $deep Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col:
     *     'customers' }]`.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return AmObject|null
     */
    public function getByIdGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?string $primaryKey = null,
        mixed $select = null,
        mixed $deep = null,
        array $other = [],
    ): ?AmObject
    {
        $asked = new GetById(
            $instance, $database, $collection, $id, $table, $noCycle, $skipHookRunning, $headers, $primaryKey,
            $select, $deep, $other,
        );
        return am_row($this->link->call('db.gen.getByIdGen', [$asked]));
    }

    /**
     * saveSingleOrMultiple without schema : inserts `saveData` as it is, one object or an array, and answers what
     * the database gives for it : on PostgreSQL the saved rows, a list even for one row. With `returnData: false`
     * it returns `{ savedRowsCount }` only.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Save.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param mixed $saveData The row to save (an object), or the rows (an array).
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param bool|null $skipConcurrencyControl Default true, if true, it will allow update by id & replace by
     *     id & master save without version field and it will not throw error when version is different.
     * @param bool|null $returnData Default true : the saved rows are returned. false : only `{ savedRowsCount
     *     }`, and the rows are not read back.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return AmSaved
     */
    public function saveSingleOrMultipleGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $saveData = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?bool $skipConcurrencyControl = null,
        ?bool $returnData = null,
        array $other = [],
    ): AmSaved
    {
        $asked = new Save(
            $instance, $database, $collection, $saveData, $table, $noCycle, $skipHookRunning, $headers,
            $skipConcurrencyControl, $returnData, $other,
        );
        return new AmSaved($this->link->call('db.gen.saveSingleOrMultipleGen', [$asked]));
    }

    /**
     * masterSave without schema : the rows are inserted as saveSingleOrMultipleGen inserts them, with the same
     * answer. With `returnData: false` it returns `{ savedRowsCount }` only.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Save.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param mixed $saveData The row to save (an object), or the rows (an array).
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param bool|null $skipConcurrencyControl Default true, if true, it will allow update by id & replace by
     *     id & master save without version field and it will not throw error when version is different.
     * @param bool|null $returnData Default true : the saved rows are returned. false : only `{ savedRowsCount
     *     }`, and the rows are not read back.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return AmSaved
     */
    public function masterSaveGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $saveData = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?bool $skipConcurrencyControl = null,
        ?bool $returnData = null,
        array $other = [],
    ): AmSaved
    {
        $asked = new Save(
            $instance, $database, $collection, $saveData, $table, $noCycle, $skipHookRunning, $headers,
            $skipConcurrencyControl, $returnData, $other,
        );
        return new AmSaved($this->link->call('db.gen.masterSaveGen', [$asked]));
    }

    /**
     * arrayOperations without schema (MongoDB) : one entry per operation, the matched rows with `_id` and the
     * changed field.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a ArrayOperations.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $find The rows to change. Required.
     * @param mixed $select The fields of the rows to answer with. Not sent by g.sys.db.arrayOperations : its
     *     rows hold `_id` and the changed field.
     * @param list<ArrayOperation|array<string, mixed>>|null $operations Run one after the other, each on every
     *     row `find` matches. Required.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<list<AmObject>>
     */
    public function arrayOperationsGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        mixed $select = null,
        ?array $operations = null,
        array $other = [],
    ): array
    {
        $asked = new ArrayOperations(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $select,
            $operations, $other,
        );
        $answered = $this->link->call('db.gen.arrayOperationsGen', [$asked]);
        return am_listed($answered, am_rows(...));
    }

    /**
     * updateById without schema : the columns of `updateData` of the row with this `id`. Returns the row, `null`
     * when there is none.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a UpdateById.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param mixed $id Value of the primary key, or of the column `primaryKey`.
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $updateData The columns to change (update by id), or the whole
     *     new row (replace by id).
     * @param string|null $primaryKey Another column to find the row by.
     * @param bool|null $upsert true : inserts the row when there is none with this id.
     * @param string|null $returnDocument 'before' : answer with the row as it was before the change. 'after' by
     *     default.
     * @param mixed $select "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
     * @param mixed $deep Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col:
     *     'customers' }]`.
     * @param bool|null $throwErrorIfRecordNotFound System will throw when record not found for the operation
     * @param bool|null $skipConcurrencyControl Default true, if true, it will allow update by id & replace by
     *     id & master save without version field and it will not throw error when version is different.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return AmObject|null
     */
    public function updateByIdGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $updateData = null,
        ?string $primaryKey = null,
        ?bool $upsert = null,
        ?string $returnDocument = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $throwErrorIfRecordNotFound = null,
        ?bool $skipConcurrencyControl = null,
        array $other = [],
    ): ?AmObject
    {
        $asked = new UpdateById(
            $instance, $database, $collection, $id, $table, $noCycle, $skipHookRunning, $headers, $updateData,
            $primaryKey, $upsert, $returnDocument, $select, $deep, $throwErrorIfRecordNotFound,
            $skipConcurrencyControl, $other,
        );
        return am_row($this->link->call('db.gen.updateByIdGen', [$asked]));
    }

    /**
     * updateMany without schema : the columns of `updateData` in every row `find` matches. Returns `{
     * updatedRowsCount }`, and `updatedRows` with `returnData: true`.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a UpdateMany.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $find The rows to change. `{}` : every row. Required.
     * @param mixed $updateData The columns to change, with their new values. Required.
     * @param bool|null $returnData Default false. true : `updatedRows` is returned too, the rows `find` matched
     *     as they are after the update.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return UpdateManyResult
     */
    public function updateManyGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        mixed $updateData = null,
        ?bool $returnData = null,
        array $other = [],
    ): UpdateManyResult
    {
        $asked = new UpdateMany(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $updateData,
            $returnData, $other,
        );
        return UpdateManyResult::of($this->link->call('db.gen.updateManyGen', [$asked]));
    }

    /**
     * replaceById without schema : the whole row with this `id` becomes `updateData`.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a UpdateById.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param mixed $id Value of the primary key, or of the column `primaryKey`.
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $updateData The columns to change (update by id), or the whole
     *     new row (replace by id).
     * @param string|null $primaryKey Another column to find the row by.
     * @param bool|null $upsert true : inserts the row when there is none with this id.
     * @param string|null $returnDocument 'before' : answer with the row as it was before the change. 'after' by
     *     default.
     * @param mixed $select "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
     * @param mixed $deep Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col:
     *     'customers' }]`.
     * @param bool|null $throwErrorIfRecordNotFound System will throw when record not found for the operation
     * @param bool|null $skipConcurrencyControl Default true, if true, it will allow update by id & replace by
     *     id & master save without version field and it will not throw error when version is different.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return AmObject|null
     */
    public function replaceByIdGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $updateData = null,
        ?string $primaryKey = null,
        ?bool $upsert = null,
        ?string $returnDocument = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $throwErrorIfRecordNotFound = null,
        ?bool $skipConcurrencyControl = null,
        array $other = [],
    ): ?AmObject
    {
        $asked = new UpdateById(
            $instance, $database, $collection, $id, $table, $noCycle, $skipHookRunning, $headers, $updateData,
            $primaryKey, $upsert, $returnDocument, $select, $deep, $throwErrorIfRecordNotFound,
            $skipConcurrencyControl, $other,
        );
        return am_row($this->link->call('db.gen.replaceByIdGen', [$asked]));
    }

    /**
     * removeById without schema : returns the removed row, `null` when there was none.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a RemoveById.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param mixed $id Value of the primary key, or of the column `primaryKey`.
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param string|null $primaryKey Another column to find the row by.
     * @param mixed $select "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
     * @param mixed $deep Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col:
     *     'customers' }]`.
     * @param bool|null $throwErrorIfRecordNotFound System will throw when record not found for the operation
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return AmObject|null
     */
    public function removeByIdGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?string $primaryKey = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $throwErrorIfRecordNotFound = null,
        array $other = [],
    ): ?AmObject
    {
        $asked = new RemoveById(
            $instance, $database, $collection, $id, $table, $noCycle, $skipHookRunning, $headers, $primaryKey,
            $select, $deep, $throwErrorIfRecordNotFound, $other,
        );
        return am_row($this->link->call('db.gen.removeByIdGen', [$asked]));
    }

    /**
     * removeByQuery without schema : removes every row `find` matches (without `find`, every row). Returns `{
     * deletedRowsCount }`, and `{ deletedRows, deletedRowsCount, ids }` with `returnData: true`.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a RemoveByQuery.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $find The rows to remove. Without it, or with `{}`, every row
     *     of the table.
     * @param bool|null $returnData Default false : only `deletedRowsCount` is returned. true : `deletedRows`
     *     and `ids` too, the rows read before they go.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return RemoveByQueryResult
     */
    public function removeByQueryGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        ?bool $returnData = null,
        array $other = [],
    ): RemoveByQueryResult
    {
        $asked = new RemoveByQuery(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $returnData,
            $other,
        );
        return RemoveByQueryResult::of($this->link->call('db.gen.removeByQueryGen', [$asked]));
    }

    /**
     * query without schema : rows matching `find`, with sort, skip, limit, select, deep, groupBy, getTotalCount.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Query.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $find The filter : a value per column, MongoDB operators ($gte,
     *     $in, $or...), dotted keys for related tables.
     * @param mixed $sort "-last_update,first_name" (- for descending), or `{ last_update: -1 }`.
     * @param int|null $skip Rows to leave out first.
     * @param int|null $limit At most this many rows.
     * @param mixed $select "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
     * @param mixed $deep Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col:
     *     'customers' }]`.
     * @param mixed $groupBy SQL databases : the columns the rows are grouped by.
     * @param bool|null $getTotalCount true : the full response holds `totalCount`, the rows `find` matches
     *     before skip and limit.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<AmObject>
     */
    public function queryGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        mixed $sort = null,
        ?int $skip = null,
        ?int $limit = null,
        mixed $select = null,
        mixed $deep = null,
        mixed $groupBy = null,
        ?bool $getTotalCount = null,
        array $other = [],
    ): array
    {
        $asked = new Query(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $sort, $skip,
            $limit, $select, $deep, $groupBy, $getTotalCount, $other,
        );
        return am_rows($this->link->call('db.gen.queryGen', [$asked]));
    }

    /**
     * queryByStream without schema : the rows given one by one to `$each`.
     *
     * @param Query|array<string, mixed>|AmObject $query What is asked : a Query, or its keys as the API takes
     *     them.
     * @param callable(AmObject): mixed $each The function each row goes to as it arrives. What it throws ends
     *     the call.
     */
    public function queryByStreamGen(Query|array|AmObject $query, callable $each): void
    {
        $this->link->stream('db.gen.queryByStreamGen', $query, $each);
    }

    /**
     * aggregate without schema (MongoDB) : the documents of the last stage of `aggregateQuery`.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Aggregate.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param list<array<string, mixed>|AmObject>|null $aggregateQuery The pipeline, an array of stages : `[{
     *     $match: { ... } }, { $group: { ... } }]`.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<AmObject>
     */
    public function aggregateGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?array $aggregateQuery = null,
        array $other = [],
    ): array
    {
        $asked = new Aggregate(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $aggregateQuery,
            $other,
        );
        return am_rows($this->link->call('db.gen.aggregateGen', [$asked]));
    }

    /**
     * count without schema : the rows `find` matches (without `find`, the whole table).
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Count.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed>|AmObject|null $find The rows to count. Without it, the whole table.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return int
     */
    public function countGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        array $other = [],
    ): int
    {
        $asked = new Count(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $other,
        );
        return am_whole($this->link->call('db.gen.countGen', [$asked]));
    }

    /**
     * distinct without schema : the distinct values of a column, or combinations of several, as objects.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Distinct.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $distinctField The column, or the columns of a combination : "first_name,pincode".
     *     Required.
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param mixed $order 'asc' (default) or 'desc', one per column : "asc,desc". Also 1 / -1, true / false.
     * @param array<string, mixed>|AmObject|null $find The rows to look at (distinctQuery).
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<AmObject>
     */
    public function distinctGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $distinctField = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        mixed $order = null,
        array|AmObject|null $find = null,
        array $other = [],
    ): array
    {
        $asked = new Distinct(
            $instance, $database, $collection, $distinctField, $table, $noCycle, $skipHookRunning, $headers, $order,
            $find, $other,
        );
        return am_rows($this->link->call('db.gen.distinctGen', [$asked]));
    }

    /**
     * distinctQuery without schema : the distinct values among the rows `find` matches.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a Distinct.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $distinctField The column, or the columns of a combination : "first_name,pincode".
     *     Required.
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param mixed $order 'asc' (default) or 'desc', one per column : "asc,desc". Also 1 / -1, true / false.
     * @param array<string, mixed>|AmObject|null $find The rows to look at (distinctQuery).
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<AmObject>
     */
    public function distinctQueryGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $distinctField = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        mixed $order = null,
        array|AmObject|null $find = null,
        array $other = [],
    ): array
    {
        $asked = new Distinct(
            $instance, $database, $collection, $distinctField, $table, $noCycle, $skipHookRunning, $headers, $order,
            $find, $other,
        );
        return am_rows($this->link->call('db.gen.distinctQueryGen', [$asked]));
    }
}

/** `$g->sys->db->gen->full` : the calls of `$g->sys->db->gen`, each with its whole answer (`ApiResponse`). */
final class AmGenFull extends AmPart
{
    protected const PATH = '$g->sys->db->gen->full';

    /**
     * `getAllGen`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in
     * it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param array<string, mixed>|AmObject|null $find
     * @param int|null $skip
     * @param int|null $limit
     * @param mixed $sort
     * @param mixed $select
     * @param mixed $deep
     * @param bool|null $getTotalCount
     * @param array<string, mixed> $other
     * @return ApiResponse<list<AmObject>>
     */
    public function getAllGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        ?int $skip = null,
        ?int $limit = null,
        mixed $sort = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $getTotalCount = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new GetAll(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $skip, $limit,
            $sort, $select, $deep, $getTotalCount, $other,
        );
        return ApiResponse::of($this->link->call('db.gen.getAllGen', [$asked, AM_FULL]), am_rows(...));
    }

    /**
     * `getByIdGen`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in
     * it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param mixed $id
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param string|null $primaryKey
     * @param mixed $select
     * @param mixed $deep
     * @param array<string, mixed> $other
     * @return ApiResponse<AmObject|null>
     */
    public function getByIdGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?string $primaryKey = null,
        mixed $select = null,
        mixed $deep = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new GetById(
            $instance, $database, $collection, $id, $table, $noCycle, $skipHookRunning, $headers, $primaryKey,
            $select, $deep, $other,
        );
        return ApiResponse::of($this->link->call('db.gen.getByIdGen', [$asked, AM_FULL]), am_row(...));
    }

    /**
     * `saveSingleOrMultipleGen`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of
     * the API are in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param mixed $saveData
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param bool|null $skipConcurrencyControl
     * @param bool|null $returnData
     * @param array<string, mixed> $other
     * @return ApiResponse<AmSaved>
     */
    public function saveSingleOrMultipleGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $saveData = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?bool $skipConcurrencyControl = null,
        ?bool $returnData = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new Save(
            $instance, $database, $collection, $saveData, $table, $noCycle, $skipHookRunning, $headers,
            $skipConcurrencyControl, $returnData, $other,
        );
        return ApiResponse::of($this->link->call('db.gen.saveSingleOrMultipleGen', [$asked, AM_FULL]), static fn ($saved) => new AmSaved($saved));
    }

    /**
     * `masterSaveGen`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param mixed $saveData
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param bool|null $skipConcurrencyControl
     * @param bool|null $returnData
     * @param array<string, mixed> $other
     * @return ApiResponse<AmSaved>
     */
    public function masterSaveGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $saveData = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?bool $skipConcurrencyControl = null,
        ?bool $returnData = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new Save(
            $instance, $database, $collection, $saveData, $table, $noCycle, $skipHookRunning, $headers,
            $skipConcurrencyControl, $returnData, $other,
        );
        return ApiResponse::of($this->link->call('db.gen.masterSaveGen', [$asked, AM_FULL]), static fn ($saved) => new AmSaved($saved));
    }

    /**
     * `arrayOperationsGen`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the
     * API are in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param array<string, mixed>|AmObject|null $find
     * @param mixed $select
     * @param list<ArrayOperation|array<string, mixed>>|null $operations
     * @param array<string, mixed> $other
     * @return ApiResponse<list<list<AmObject>>>
     */
    public function arrayOperationsGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        mixed $select = null,
        ?array $operations = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new ArrayOperations(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $select,
            $operations, $other,
        );
        $answered = $this->link->call('db.gen.arrayOperationsGen', [$asked, AM_FULL]);
        return ApiResponse::of($answered, static fn ($items) => am_listed($items, am_rows(...)));
    }

    /**
     * `updateByIdGen`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param mixed $id
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param array<string, mixed>|AmObject|null $updateData
     * @param string|null $primaryKey
     * @param bool|null $upsert
     * @param string|null $returnDocument
     * @param mixed $select
     * @param mixed $deep
     * @param bool|null $throwErrorIfRecordNotFound
     * @param bool|null $skipConcurrencyControl
     * @param array<string, mixed> $other
     * @return ApiResponse<AmObject|null>
     */
    public function updateByIdGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $updateData = null,
        ?string $primaryKey = null,
        ?bool $upsert = null,
        ?string $returnDocument = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $throwErrorIfRecordNotFound = null,
        ?bool $skipConcurrencyControl = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new UpdateById(
            $instance, $database, $collection, $id, $table, $noCycle, $skipHookRunning, $headers, $updateData,
            $primaryKey, $upsert, $returnDocument, $select, $deep, $throwErrorIfRecordNotFound,
            $skipConcurrencyControl, $other,
        );
        return ApiResponse::of($this->link->call('db.gen.updateByIdGen', [$asked, AM_FULL]), am_row(...));
    }

    /**
     * `updateManyGen`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param array<string, mixed>|AmObject|null $find
     * @param mixed $updateData
     * @param bool|null $returnData
     * @param array<string, mixed> $other
     * @return ApiResponse<UpdateManyResult>
     */
    public function updateManyGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        mixed $updateData = null,
        ?bool $returnData = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new UpdateMany(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $updateData,
            $returnData, $other,
        );
        return ApiResponse::of($this->link->call('db.gen.updateManyGen', [$asked, AM_FULL]), UpdateManyResult::of(...));
    }

    /**
     * `replaceByIdGen`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API
     * are in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param mixed $id
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param array<string, mixed>|AmObject|null $updateData
     * @param string|null $primaryKey
     * @param bool|null $upsert
     * @param string|null $returnDocument
     * @param mixed $select
     * @param mixed $deep
     * @param bool|null $throwErrorIfRecordNotFound
     * @param bool|null $skipConcurrencyControl
     * @param array<string, mixed> $other
     * @return ApiResponse<AmObject|null>
     */
    public function replaceByIdGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $updateData = null,
        ?string $primaryKey = null,
        ?bool $upsert = null,
        ?string $returnDocument = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $throwErrorIfRecordNotFound = null,
        ?bool $skipConcurrencyControl = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new UpdateById(
            $instance, $database, $collection, $id, $table, $noCycle, $skipHookRunning, $headers, $updateData,
            $primaryKey, $upsert, $returnDocument, $select, $deep, $throwErrorIfRecordNotFound,
            $skipConcurrencyControl, $other,
        );
        return ApiResponse::of($this->link->call('db.gen.replaceByIdGen', [$asked, AM_FULL]), am_row(...));
    }

    /**
     * `removeByIdGen`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param mixed $id
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param string|null $primaryKey
     * @param mixed $select
     * @param mixed $deep
     * @param bool|null $throwErrorIfRecordNotFound
     * @param array<string, mixed> $other
     * @return ApiResponse<AmObject|null>
     */
    public function removeByIdGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        mixed $id = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?string $primaryKey = null,
        mixed $select = null,
        mixed $deep = null,
        ?bool $throwErrorIfRecordNotFound = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new RemoveById(
            $instance, $database, $collection, $id, $table, $noCycle, $skipHookRunning, $headers, $primaryKey,
            $select, $deep, $throwErrorIfRecordNotFound, $other,
        );
        return ApiResponse::of($this->link->call('db.gen.removeByIdGen', [$asked, AM_FULL]), am_row(...));
    }

    /**
     * `removeByQueryGen`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API
     * are in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param array<string, mixed>|AmObject|null $find
     * @param bool|null $returnData
     * @param array<string, mixed> $other
     * @return ApiResponse<RemoveByQueryResult>
     */
    public function removeByQueryGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        ?bool $returnData = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new RemoveByQuery(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $returnData,
            $other,
        );
        return ApiResponse::of($this->link->call('db.gen.removeByQueryGen', [$asked, AM_FULL]), RemoveByQueryResult::of(...));
    }

    /**
     * `queryGen`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in
     * it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param array<string, mixed>|AmObject|null $find
     * @param mixed $sort
     * @param int|null $skip
     * @param int|null $limit
     * @param mixed $select
     * @param mixed $deep
     * @param mixed $groupBy
     * @param bool|null $getTotalCount
     * @param array<string, mixed> $other
     * @return ApiResponse<list<AmObject>>
     */
    public function queryGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        mixed $sort = null,
        ?int $skip = null,
        ?int $limit = null,
        mixed $select = null,
        mixed $deep = null,
        mixed $groupBy = null,
        ?bool $getTotalCount = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new Query(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $sort, $skip,
            $limit, $select, $deep, $groupBy, $getTotalCount, $other,
        );
        return ApiResponse::of($this->link->call('db.gen.queryGen', [$asked, AM_FULL]), am_rows(...));
    }

    /**
     * `aggregateGen`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param list<array<string, mixed>|AmObject>|null $aggregateQuery
     * @param array<string, mixed> $other
     * @return ApiResponse<list<AmObject>>
     */
    public function aggregateGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        ?array $aggregateQuery = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new Aggregate(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $aggregateQuery,
            $other,
        );
        return ApiResponse::of($this->link->call('db.gen.aggregateGen', [$asked, AM_FULL]), am_rows(...));
    }

    /**
     * `countGen`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in
     * it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param array<string, mixed>|AmObject|null $find
     * @param array<string, mixed> $other
     * @return ApiResponse<int>
     */
    public function countGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        array|AmObject|null $find = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new Count(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $headers, $find, $other,
        );
        return ApiResponse::of($this->link->call('db.gen.countGen', [$asked, AM_FULL]), am_whole(...));
    }

    /**
     * `distinctGen`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $distinctField
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param mixed $order
     * @param array<string, mixed>|AmObject|null $find
     * @param array<string, mixed> $other
     * @return ApiResponse<list<AmObject>>
     */
    public function distinctGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $distinctField = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        mixed $order = null,
        array|AmObject|null $find = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new Distinct(
            $instance, $database, $collection, $distinctField, $table, $noCycle, $skipHookRunning, $headers, $order,
            $find, $other,
        );
        return ApiResponse::of($this->link->call('db.gen.distinctGen', [$asked, AM_FULL]), am_rows(...));
    }

    /**
     * `distinctQueryGen`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API
     * are in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $distinctField
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed>|AmObject|null $headers
     * @param mixed $order
     * @param array<string, mixed>|AmObject|null $find
     * @param array<string, mixed> $other
     * @return ApiResponse<list<AmObject>>
     */
    public function distinctQueryGen(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $distinctField = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array|AmObject|null $headers = null,
        mixed $order = null,
        array|AmObject|null $find = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new Distinct(
            $instance, $database, $collection, $distinctField, $table, $noCycle, $skipHookRunning, $headers, $order,
            $find, $other,
        );
        return ApiResponse::of($this->link->call('db.gen.distinctQueryGen', [$asked, AM_FULL]), am_rows(...));
    }
}

/**
 * `$g->sys->system` : The system APIs : encrypt, decrypt, hash, getToken, getSecret, callExternalApi, executeQuery,
 * getTableMeta, createIndexes, getIndexes, emitEvent, emitEventWS, data validations...
 */
final class AmSystem extends AmPart
{
    protected const PATH = '$g->sys->system';

    /** The same calls, each with its whole answer : `success`, `statusCode`, `data`, `errors`… */
    public readonly AmSystemFull $full;

    public function __construct(AmLink $link)
    {
        parent::__construct($link);
        $this->full = new AmSystemFull($link);
    }

    /**
     * Encrypts any value (serialized first, so decrypt gives the same type back) with
     * `common.encryptionAlgorithmFETransfer` and `common.secretFETransfer` of your secret (the keys an app can
     * decrypt with), or with the `algorithm` and `pass` given. Returns the encrypted text.
     *
     * @param mixed $data
     * @return string
     */
    public function encrypt(mixed $data): string
    {
        return am_text($this->link->call('system.encrypt', [$data]));
    }

    /**
     * encrypt with the algorithm and the key given, in place of the ones of your secret : `AES`, `RC4` or
     * `TRIPLEDES`.
     *
     * @param mixed $data
     * @param string $algorithm
     * @param string|null $pass
     * @return string
     */
    public function encryptWith(mixed $data, string $algorithm, ?string $pass = null): string
    {
        return am_text($this->link->call('system.encrypt', am_args($data, $algorithm, $pass)));
    }

    /**
     * Decrypts a text of encrypt, with the same algorithm and key : the value comes back with its type (an object
     * for an object). `null` when the text does not decrypt with the key.
     *
     * @param string $data
     * @return mixed
     */
    public function decrypt(string $data): mixed
    {
        return $this->link->call('system.decrypt', [$data]);
    }

    /**
     * decrypt with the algorithm and the key given, in place of the ones of your secret.
     *
     * @param string $data
     * @param string $algorithm
     * @param string|null $pass
     * @return mixed
     */
    public function decryptWith(string $data, string $algorithm, ?string $pass = null): mixed
    {
        return $this->link->call('system.decrypt', am_args($data, $algorithm, $pass));
    }

    /**
     * Hashes any value (SHA256, with `common.nonce` of your secret, else `common.secret`) : the same value always
     * gives the same hex string, the one a field with `conversions: { hashing: true }` stores. Compare hashes, not
     * values.
     *
     * @param mixed $data
     * @return string
     */
    public function hash(mixed $data): string
    {
        return am_text($this->link->call('system.hash', [$data]));
    }

    /**
     * Reads your secret : `name` is a path with dots ('stripe.apiKey', 'common.connectionString.mysql_8'), a path
     * to an object gives the object, and an array of paths gives an array of values. `fromSecretName` reads another
     * secret of your account than the default one. A name your default secret has no value for is read from the
     * environment : the variables the server lists in `am__secretsFromEnvironment`, and for a project moved from
     * Supabase the secrets of its Edge Functions. The page Secrets shows them as read-only cards.
     *
     * @param string $name
     * @param string|null $fromSecretName
     * @return mixed
     */
    public function getSecret(string $name, ?string $fromSecretName = null): mixed
    {
        return $this->link->call('system.getSecret', am_args($name, $fromSecretName));
    }

    /**
     * getSecret for several paths : their values, in the same order.
     *
     * @param list<string> $names
     * @param string|null $fromSecretName
     * @return list<mixed>
     */
    public function getSecrets(array $names, ?string $fromSecretName = null): array
    {
        return am_values($this->link->call('system.getSecret', am_args($names, $fromSecretName)));
    }

    /**
     * Calls an HTTP API from the server : `{ url, method, headers, queryParams, body, timeout }`. Returns its
     * answer `{ statusCode, ok, headers, body }`, the body parsed when it is JSON. `bodyType` sends a form, files
     * or bytes, `auth` says who asks, `responseType` and `download` say how the answer is given, `followRedirects`,
     * `retry`, `throwOnError` and `allowFailure` what happens on the way.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $url Target API endpoint URL. Required. Or
     *     every key at once, as the API takes them : an array, a CallExternalApi.
     * @param string|null $method HTTP method for the request.
     *     Default : 'GET'
     * @param int|null $timeout Request timeout in milliseconds.
     * @param mixed $body Request body payload : an object or an array is sent as JSON, a text as it is.
     *     `bodyType` sends it as a form, as a form of several parts with files, as XML or as bytes.
     * @param array<string, mixed>|AmObject|null $queryParams URL query parameters.
     * @param array<string, mixed>|AmObject|null $headers HTTP request headers.
     * @param string|null $id Unique identifier for this API call (useful for referencing in pre/post
     *     processing).
     * @param list<DataProcess|array<string, mixed>>|null $preProcess Data transformations to apply before
     *     making the request.
     * @param list<DataProcess|array<string, mixed>>|null $postProcess Data transformations to apply after
     *     receiving the response.
     * @param array<string, mixed>|AmObject|null $pathParams Values for the placeholders of the URL : `{ id: 42
     *     }` fills `:id` and `{id}` of 'https://api.example.com/customers/:id'. Each value is written as a part of
     *     a path (`a/b` is `a%2Fb`).
     * @param string|null $queryArrayFormat How a list of `queryParams` is written : 'json' is `ids=[1,2]`,
     *     'repeat' is `ids=1&ids=2`, 'brackets' is `ids[]=1&ids[]=2`, 'comma' is `ids=1,2`.
     *     Default : 'json'
     * @param string|null $bodyType The form the body is sent in : 'json', 'form'
     *     (application/x-www-form-urlencoded), 'multipart' (multipart/form-data : every key of the body is a field,
     *     and `{ file: 'reports/a.pdf' }` a file of the uploads folder), 'text', 'xml', or 'binary' (bytes, their
     *     Base64 text, or `{ file }`). Without it an object is sent as JSON, or as the form its `content-type`
     *     header names, and a text as it is.
     * @param array<string, mixed>|AmObject|null $auth Who asks : `{ type: 'basic', username, password }`, `{
     *     type: 'bearer', token }`, `{ type: 'apiKey', name, value, in: 'header' | 'query' }`, or `{ type:
     *     'oauth2', tokenUrl, clientId, clientSecret, scope }`, whose token is asked for, kept until it ends and
     *     renewed when the API refuses it.
     * @param string|null $responseType How the body of the answer is given : 'auto' (JSON when it is JSON, else
     *     its text, and its bytes when it is no text), 'json' (anything else is an error), 'text', 'base64' (its
     *     bytes as Base64 text) or 'buffer' (its bytes).
     *     Default : 'auto'
     * @param mixed $download Saves the body of the answer as a file of the uploads folder, and answers with
     *     `file` : `true` for a place of its own, the place of the file ('reports/a.pdf'), a folder ('reports/'),
     *     or `{ path, fileName }`. Redirects are followed. An answer whose status is not 200 to 299 is no file : it
     *     is given as any other answer.
     * @param mixed $followRedirects Follows the redirects of the answer : `true` for 10 at most, or how many.
     *     Another server is not sent the `authorization` and `cookie` headers.
     *     Default : false
     * @param mixed $retry Sends the request again when it failed : how many times, or `{ count, delay, factor,
     *     maxDelay, statusCodes, onNetworkError }`. The statuses 408, 429, 500, 502, 503 and 504 are tried again,
     *     and a request which got no answer ; a `Retry-After` header of the answer is waited for.
     * @param bool|null $throwOnError Throws when the status of the answer is 400 or above : the error has the
     *     status as its `code`, and the `statusCode`, the `headers` and the `body` of the answer.
     *     Default : false
     * @param bool|null $allowFailure The call may fail : a failure is not thrown, the answer has `ok: false`
     *     and the `error`, and the calls after it run.
     *     Default : false
     * @param int|null $maxResponseSize The most bytes of the answer : 64 MB when it is not given, 2 GB for a
     *     `download`.
     * @param bool|null $onlyPublicAddresses The address has to be on the internet : for one somebody typed (a
     *     webhook, a domain). The server looks it up once and refuses it when it leads to the machine itself, to a
     *     private network or to the metadata of a cloud, and so does each redirect which is followed. The error
     *     says no more than that.
     *     Default : false
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return ExternalApiResponse
     */
    public function callExternalApi(
        string|array|AmParams|AmObject|null $url = null,
        ?string $method = null,
        ?int $timeout = null,
        mixed $body = null,
        array|AmObject|null $queryParams = null,
        array|AmObject|null $headers = null,
        ?string $id = null,
        ?array $preProcess = null,
        ?array $postProcess = null,
        array|AmObject|null $pathParams = null,
        ?string $queryArrayFormat = null,
        ?string $bodyType = null,
        array|AmObject|null $auth = null,
        ?string $responseType = null,
        mixed $download = null,
        mixed $followRedirects = null,
        mixed $retry = null,
        ?bool $throwOnError = null,
        ?bool $allowFailure = null,
        ?int $maxResponseSize = null,
        ?bool $onlyPublicAddresses = null,
        array $other = [],
    ): ExternalApiResponse
    {
        $asked = new CallExternalApi(
            $url, $method, $timeout, $body, $queryParams, $headers, $id, $preProcess, $postProcess, $pathParams,
            $queryArrayFormat, $bodyType, $auth, $responseType, $download, $followRedirects, $retry, $throwOnError,
            $allowFailure, $maxResponseSize, $onlyPublicAddresses, $other,
        );
        return ExternalApiResponse::of($this->link->call('system.callExternalApi', [$asked]));
    }

    /**
     * Several calls : a list runs them one after the other, `{ type: 'parallel', data: [...] }` at once, and groups
     * nest. `id` names a call, `preProcess` and `postProcess` copy values between calls. Gives a list of answers,
     * nested like the calls.
     *
     * @param mixed $data
     * @return list<mixed>
     */
    public function callExternalApis(mixed $data): array
    {
        return am_values($this->link->call('system.callExternalApi', [$data]));
    }

    /**
     * A token : of an API user (`{ u, p }`, without name), of a person with the `name` of a DB token generator (`{
     * name, u, p }`), or a new one from a `refresh_token`. Returns `{ token, refresh_token, expires_in }`.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $u Username. Or every key at once, as the API
     *     takes them : an array, a GetToken.
     * @param string|null $p Password.
     * @param string|null $name Name of token generator
     * @param string|null $refreshToken Refresh token for obtaining a new access token without
     *     re-authenticating.
     * @param int|null $expiresInSeconds Token expiration time in seconds. Used to get only AM user token.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return TokenResponse
     */
    public function getToken(
        string|array|AmParams|AmObject|null $u = null,
        ?string $p = null,
        ?string $name = null,
        ?string $refreshToken = null,
        ?int $expiresInSeconds = null,
        array $other = [],
    ): TokenResponse
    {
        $asked = new GetToken(
            $u, $p, $name, $refreshToken, $expiresInSeconds, $other,
        );
        return TokenResponse::of($this->link->call('system.getToken', [$asked]));
    }

    /**
     * Several tokens in one call : the answers in the same order.
     *
     * @param list<GetToken|array<string, mixed>> $data
     * @return list<TokenResponse>
     */
    public function getTokens(array $data): array
    {
        $answered = $this->link->call('system.getToken', [$data]);
        return am_listed($answered, TokenResponse::of(...));
    }

    /**
     * Runs a query of your own on an instance : SQL text on SQL databases, a command object on MongoDB (`{ dbStats:
     * 1 }`). Returns what the driver returns, the rows for a SELECT. `database` : required on MongoDB and
     * PostgreSQL.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a ExecuteQuery.
     * @param mixed $query You can give SQL query for SQL based databases.
     *     PostgreSQL = { text: "SELECT * FROM tasks WHERE owner = $1", values: [owner] } keeps the values apart
     *     from the SQL.
     *     MongoDB = You can give object which will be passed in "command" function. ex:
     *     https://www.mongodb.com/docs/drivers/node/current/usage-examples/command/ Supported commands :
     *     https://www.mongodb.com/docs/v6.0/reference/command/ Required.
     * @param string|null $database Required on PostgreSQL and MongoDB.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param array<string, mixed>|AmObject|null $headers Headers of the call : x-am-response-case,
     *     x-am-cache-control...
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return mixed
     */
    public function executeQuery(
        string|array|AmParams|AmObject|null $instance = null,
        mixed $query = null,
        ?string $database = null,
        ?string $collection = null,
        array|AmObject|null $headers = null,
        array $other = [],
    ): mixed
    {
        $asked = new ExecuteQuery(
            $instance, $query, $database, $collection, $headers, $other,
        );
        return $this->link->call('system.executeQuery', [$asked]);
    }

    /**
     * The columns of a table as the database sees them : name, path, type... On MongoDB, sampled from the
     * documents. Handy in a migration which adds a column once.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a GetTableMeta.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<TableMetaField>
     */
    public function getTableMeta(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array $other = [],
    ): array
    {
        $asked = new GetTableMeta(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $other,
        );
        $answered = $this->link->call('system.getTableMeta', [$asked]);
        return am_listed($answered, TableMetaField::of(...));
    }

    /**
     * getTableMeta for several tables : one list of columns per table, in the same order.
     *
     * @param list<GetTableMeta|array<string, mixed>> $data
     * @return list<list<TableMetaField>>
     */
    public function getTableMetas(array $data): array
    {
        $answered = $this->link->call('system.getTableMeta', [$data]);
        return am_listed($answered, static fn ($items) => am_listed($items, TableMetaField::of(...)));
    }

    /**
     * Creates indexes on your tables and collections, on any of your databases, in one call. With ifNotExists (the
     * default) an index that is there already, by name or by the same fields, is reported as EXISTS and left alone,
     * so the call can run again and again : a migration script can rely on it.
     *
     * @param array<string, mixed>|AmParams|AmObject|null $keys Every key at once, as the API takes them : an
     *     array, a CreateIndexes.
     * @param list<IndexDefinition|array<string, mixed>>|null $indexes The indexes to create. Required.
     * @param bool|null $ifNotExists Default true : an index which exists already (same name, or same fields) is
     *     reported as EXISTS, not created twice.
     * @param bool|null $continueOnError Default true : a failed index does not stop the others, its result says
     *     FAILED. False : the first failure throws.
     * @param bool|null $skipUnindexable Default true : a field the database can not put in a plain index (TEXT,
     *     BLOB, JSON...) makes the index SKIPPED instead of FAILED.
     * @param string|null $source Who asks, for the index log : "MIGRATION_SCRIPT" from a migration script,
     *     "SYSTEM_API" when missing.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<IndexOperationResult>
     */
    public function createIndexes(
        array|AmParams|AmObject|null $keys = null,
        ?array $indexes = null,
        ?bool $ifNotExists = null,
        ?bool $continueOnError = null,
        ?bool $skipUnindexable = null,
        ?string $source = null,
        array $other = [],
    ): array
    {
        $asked = new CreateIndexes(
            $keys, $indexes, $ifNotExists, $continueOnError, $skipUnindexable, $source, $other,
        );
        $answered = $this->link->call('system.createIndexes', [$asked]);
        return am_listed($answered, IndexOperationResult::of(...));
    }

    /**
     * Drops indexes by name. With ifExists (the default) a missing index is reported as NOT_FOUND, not as an error.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a DropIndexes.
     * @param string|null $database Database name. Required.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param list<string>|null $indexes Names of the indexes to drop. Required.
     * @param bool|null $ifExists Default true : a missing index is reported as NOT_FOUND.
     * @param bool|null $continueOnError Default true.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<IndexOperationResult>
     */
    public function dropIndexes(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?array $indexes = null,
        ?bool $ifExists = null,
        ?bool $continueOnError = null,
        array $other = [],
    ): array
    {
        $asked = new DropIndexes(
            $instance, $database, $collection, $table, $indexes, $ifExists, $continueOnError, $other,
        );
        $answered = $this->link->call('system.dropIndexes', [$asked]);
        return am_listed($answered, IndexOperationResult::of(...));
    }

    /**
     * dropIndexes for several tables in one call.
     *
     * @param list<DropIndexes|array<string, mixed>> $data
     * @return list<IndexOperationResult>
     */
    public function dropIndexesOfMany(array $data): array
    {
        $answered = $this->link->call('system.dropIndexes', [$data]);
        return am_listed($answered, IndexOperationResult::of(...));
    }

    /**
     * The indexes of a table or collection : name, fields with their order, unique.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a GetIndexes.
     * @param string|null $database Database name. Required.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<IndexInfo>
     */
    public function getIndexes(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        array $other = [],
    ): array
    {
        $asked = new GetIndexes(
            $instance, $database, $collection, $table, $other,
        );
        $answered = $this->link->call('system.getIndexes', [$asked]);
        return am_listed($answered, IndexInfo::of(...));
    }

    /**
     * The indexes of several tables : one list per table, in the same order.
     *
     * @param list<GetIndexes|array<string, mixed>> $data
     * @return list<list<IndexInfo>>
     */
    public function getIndexesOfMany(array $data): array
    {
        $answered = $this->link->call('system.getIndexes', [$data]);
        return am_listed($answered, static fn ($items) => am_listed($items, IndexInfo::of(...)));
    }

    /**
     * Makes the changes the panel recorded into a migration script, in order, and is safe to run again and again :
     * what a change makes and is there already is left as it is (ALREADY_APPLIED), what it made before and is
     * missing (a table removed by hand) is made again (APPLIED), the rest runs once per server. The first which
     * fails throws. Any code can call it : a migration script, a custom API, a scheduler, code sent from the API
     * Testing page.
     *
     * @param array<string, mixed>|AmParams|AmObject|null $keys Every key at once, as the API takes them : an
     *     array, a ApplyRecordedChanges.
     * @param list<array<string, mixed>|AmObject>|null $changes The CHANGES list of the script, in order.
     *     Required.
     * @param bool|null $dryRun True : nothing runs, each change says whether it would (PENDING).
     * @param string|null $script The name of the script, kept in the log of this server.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<RecordedChangeResult>
     */
    public function applyRecordedChanges(
        array|AmParams|AmObject|null $keys = null,
        ?array $changes = null,
        ?bool $dryRun = null,
        ?string $script = null,
        array $other = [],
    ): array
    {
        $asked = new ApplyRecordedChanges(
            $keys, $changes, $dryRun, $script, $other,
        );
        $answered = $this->link->call('system.applyRecordedChanges', [$asked]);
        return am_listed($answered, RecordedChangeResult::of(...));
    }

    /**
     * Takes a lock shared by every run of your code, on every server and in every runner : one run at a time does
     * what it guards (or `maxHolders` runs). Give a name, or `{ name, ttlSeconds, waitSeconds, tries, retryDelayMs,
     * maxHolders }`. While others hold it the answer is `acquired: false` at once, unless the call waits for it.
     * The lock frees itself after ttlSeconds (60 by default) : a run which crashes never blocks the others. Code
     * only : no system API answers it over HTTP.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $name The name of the lock : any text of up to
     *     256 characters, of your account only. Runs which ask for the same name share the lock, on every server.
     *     Required. Or every key at once, as the API takes them : an array, a GetLock.
     * @param int|float|null $ttlSeconds The lock frees itself this many seconds after it was taken (or kept
     *     longer), even when the code which holds it never releases it : a crash, a timeout, a server which went
     *     away. 60 by default ; fractions allowed, up to 30 days.
     * @param int|float|null $waitSeconds How long to wait for the lock while others hold it, in seconds : 0
     *     (the default) answers at once. A waiting call gets the lock as soon as it is released.
     * @param int|null $tries How many times to ask for the lock at most. Without waitSeconds : 1 by default ;
     *     with it, as many as the wait leaves room for.
     * @param int|null $retryDelayMs The pause between two tries, in milliseconds : 100 by default. A release
     *     wakes a waiting call at once, whatever the pause.
     * @param int|null $maxHolders How many runs may hold the lock at once : 1 by default (one at a time). With
     *     3, three runs work at once and the fourth waits : a limit of how many call a service together.
     * @param string|null $token The token of a lock you hold : getLock keeps that hold for ttlSeconds more,
     *     with the same token, and takes nothing else. A hold which ended is taken again when the lock is free.
     * @param bool|null $throwIfNotAcquired Throw an error when the lock was not taken, instead of answering
     *     acquired false.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return Lock
     */
    public function getLock(
        string|array|AmParams|AmObject|null $name = null,
        int|float|null $ttlSeconds = null,
        int|float|null $waitSeconds = null,
        ?int $tries = null,
        ?int $retryDelayMs = null,
        ?int $maxHolders = null,
        ?string $token = null,
        ?bool $throwIfNotAcquired = null,
        array $other = [],
    ): Lock
    {
        $asked = new GetLock(
            $name, $ttlSeconds, $waitSeconds, $tries, $retryDelayMs, $maxHolders, $token, $throwIfNotAcquired,
            $other,
        );
        return Lock::of($this->link->call('system.getLock', [$asked]));
    }

    /**
     * Releases a lock getLock gave you : a run which waits for it gets it at once. `true` when your code held it
     * until now, `false` when its hold had ended (its ttlSeconds were over : others may have held it meanwhile).
     * Give the lock, or its token ; a lock which was not taken releases nothing (`false`). Code only, as getLock.
     *
     * @param string $token
     * @return bool
     */
    public function releaseLock(string $token): bool
    {
        return am_flag($this->link->call('system.releaseLock', [$token]));
    }

    /**
     * Whether what a caller sent was signed with a secret only you two know : the webhooks of Stripe, GitHub,
     * Shopify. The comparison takes as long for a wrong signature as for a right one, so nobody finds the right one
     * by its time. `true` or `false`, never an error for a wrong signature. Without `payload` the `signature` is
     * compared with the secret itself : a shared key. Code only : no system API answers it over HTTP.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $secret The secret you share with the caller.
     *     An empty one is an error : it would let everybody in. Required. Or every key at once, as the API takes
     *     them : an array, a VerifySignature.
     * @param string|null $signature The signature as the caller sent it, in hex or in Base64. What stands
     *     before it (`sha256=`) is left out. Required.
     * @param string|null $payload What the caller signed : the body as it came, often with a time before it.
     *     Without it, `signature` is a shared key : compared with the secret itself.
     * @param string|null $payloadEncoding 'utf8' (the default), or 'base64' for a payload like `g.req.rawBody`.
     * @param string|null $algorithm The hash of the HMAC : 'sha256' by default.
     * @param mixed $timestamp When the caller signed it (seconds or milliseconds since 1970, or a date), for a
     *     signature which counts for a while only. Sign it with the payload, else anybody can change it.
     * @param int|null $toleranceSeconds With `timestamp` : how old a signature may be. 300 by default.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return bool
     */
    public function verifySignature(
        string|array|AmParams|AmObject|null $secret = null,
        ?string $signature = null,
        ?string $payload = null,
        ?string $payloadEncoding = null,
        ?string $algorithm = null,
        mixed $timestamp = null,
        ?int $toleranceSeconds = null,
        array $other = [],
    ): bool
    {
        $asked = new VerifySignature(
            $secret, $signature, $payload, $payloadEncoding, $algorithm, $timestamp, $toleranceSeconds, $other,
        );
        return am_flag($this->link->call('system.verifySignature', [$asked]));
    }

    /**
     * Emits an event of your account : its listeners run with `eventData` (their `g.req.eventData`), every one of
     * them or only the ones named in `executeListeners`. Returns the event with `outputArr`, what each listener
     * returned.
     *
     * @param string $eventName
     * @param mixed $eventData
     * @param list<string>|null $executeListeners
     * @return EmittedEvent
     */
    public function emitEvent(
        string $eventName,
        mixed $eventData = null,
        ?array $executeListeners = null,
    ): EmittedEvent
    {
        return EmittedEvent::of($this->link->call('system.emitEvent', am_args($eventName, $eventData, $executeListeners)));
    }

    /**
     * Sends `eventData` to the clients subscribed to this WebSocket event of your account. Returns how many
     * subscriptions it reached.
     *
     * @param string $eventName
     * @param mixed $eventData
     * @return int
     */
    public function emitEventWS(string $eventName, mixed $eventData = null): int
    {
        return am_whole($this->link->call('system.emitEventWS', am_args($eventName, $eventData)));
    }

    /**
     * Runs the schema of a table on `data` without writing anything : the errors a save would give (`sendingTo:
     * 'UPDATE'` : an update by id, only the fields present are checked). `[]` when the data is fine ; an array of
     * data gives one list per object.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a IsValidDataForTable.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param mixed $data One object, or an array of objects : then one error list per object. Required.
     * @param string|null $sendingTo 'SAVE' (default) : the required fields must be there. 'UPDATE' : only the
     *     fields present are checked.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<ResponseError>
     */
    public function isValidDataForTable(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        mixed $data = null,
        ?string $sendingTo = null,
        array $other = [],
    ): array
    {
        $asked = new IsValidDataForTable(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $data, $sendingTo, $other,
        );
        $answered = $this->link->call('system.isValidDataForTable', [$asked]);
        return am_listed($answered, ResponseError::of(...));
    }

    /**
     * Several checks : one list of errors per item, in the same order.
     *
     * @param list<IsValidDataForTable|array<string, mixed>> $data
     * @return list<list<ResponseError>>
     */
    public function isValidDataForTables(array $data): array
    {
        $answered = $this->link->call('system.isValidDataForTable', [$data]);
        return am_listed($answered, static fn ($items) => am_listed($items, ResponseError::of(...)));
    }

    /**
     * Checks `data` against the body (`type: 'BODY'`) or query params (`'QUERY_PARAMS'`) schema of a custom API,
     * without calling it. `[]` when fine.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $name Name of the custom API. Required. Or
     *     every key at once, as the API takes them : an array, a IsValidDataForCustomAPI.
     * @param mixed $data The data to check. Required.
     * @param string|null $type 'BODY' : against the schema of the body of the API. 'QUERY_PARAMS' : against the
     *     schema of its query params. Required.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return list<ResponseError>
     */
    public function isValidDataForCustomAPI(
        string|array|AmParams|AmObject|null $name = null,
        mixed $data = null,
        ?string $type = null,
        array $other = [],
    ): array
    {
        $asked = new IsValidDataForCustomAPI(
            $name, $data, $type, $other,
        );
        $answered = $this->link->call('system.isValidDataForCustomAPI', [$asked]);
        return am_listed($answered, ResponseError::of(...));
    }

    /**
     * Several checks : one list of errors per item, in the same order.
     *
     * @param list<IsValidDataForCustomAPI|array<string, mixed>> $data
     * @return list<list<ResponseError>>
     */
    public function isValidDataForCustomAPIs(array $data): array
    {
        $answered = $this->link->call('system.isValidDataForCustomAPI', [$data]);
        return am_listed($answered, static fn ($items) => am_listed($items, ResponseError::of(...)));
    }

    /**
     * Opens a connection with this connection string and closes it : `{ success: true, data: true }` when the
     * database answers, else `{ success: false, data: false, error }`. An array gives an array.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $connectionString The connection string to try.
     *     Required. Or every key at once, as the API takes them : an array, a IsValidConnectionString.
     * @param string|null $instanceType The kind of its database : 'MONGO_DB', 'MYSQL_DB', 'MARIA_DB' or
     *     'POSTGRE_SQL_DB'. Required.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return Checked
     */
    public function isValidConnectionString(
        string|array|AmParams|AmObject|null $connectionString = null,
        ?string $instanceType = null,
        array $other = [],
    ): Checked
    {
        $asked = new IsValidConnectionString(
            $connectionString, $instanceType, $other,
        );
        return Checked::of($this->link->call('system.isValidConnectionString', [$asked]));
    }

    /**
     * isValidConnectionString for several connection strings : one answer per item, in the same order.
     *
     * @param list<IsValidConnectionString|array<string, mixed>> $data
     * @return list<Checked>
     */
    public function isValidConnectionStrings(array $data): array
    {
        $answered = $this->link->call('system.isValidConnectionString', [$data]);
        return am_listed($answered, Checked::of(...));
    }
}

/** `$g->sys->system->full` : the calls of `$g->sys->system`, each with its whole answer (`ApiResponse`). */
final class AmSystemFull extends AmPart
{
    protected const PATH = '$g->sys->system->full';

    /**
     * `encrypt`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in it
     * : they are not thrown.
     *
     * @param mixed $data
     * @return ApiResponse<string>
     */
    public function encrypt(mixed $data): ApiResponse
    {
        return ApiResponse::of($this->link->call('system.encrypt', [$data, AM_FULL]), am_text(...));
    }

    /**
     * `encryptWith`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param mixed $data
     * @param string $algorithm
     * @param string|null $pass
     * @return ApiResponse<string>
     */
    public function encryptWith(mixed $data, string $algorithm, ?string $pass = null): ApiResponse
    {
        return ApiResponse::of($this->link->call('system.encrypt', [...am_args($data, $algorithm, $pass), AM_FULL]), am_text(...));
    }

    /**
     * `decrypt`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in it
     * : they are not thrown.
     *
     * @param string $data
     * @return ApiResponse<mixed>
     */
    public function decrypt(string $data): ApiResponse
    {
        return ApiResponse::of($this->link->call('system.decrypt', [$data, AM_FULL]));
    }

    /**
     * `decryptWith`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param string $data
     * @param string $algorithm
     * @param string|null $pass
     * @return ApiResponse<mixed>
     */
    public function decryptWith(string $data, string $algorithm, ?string $pass = null): ApiResponse
    {
        return ApiResponse::of($this->link->call('system.decrypt', [...am_args($data, $algorithm, $pass), AM_FULL]));
    }

    /**
     * `hash`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in it :
     * they are not thrown.
     *
     * @param mixed $data
     * @return ApiResponse<string>
     */
    public function hash(mixed $data): ApiResponse
    {
        return ApiResponse::of($this->link->call('system.hash', [$data, AM_FULL]), am_text(...));
    }

    /**
     * `getSecret`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in
     * it : they are not thrown.
     *
     * @param string $name
     * @param string|null $fromSecretName
     * @return ApiResponse<mixed>
     */
    public function getSecret(string $name, ?string $fromSecretName = null): ApiResponse
    {
        return ApiResponse::of($this->link->call('system.getSecret', [...am_args($name, $fromSecretName), AM_FULL]));
    }

    /**
     * `getSecrets`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in
     * it : they are not thrown.
     *
     * @param list<string> $names
     * @param string|null $fromSecretName
     * @return ApiResponse<list<mixed>>
     */
    public function getSecrets(array $names, ?string $fromSecretName = null): ApiResponse
    {
        return ApiResponse::of($this->link->call('system.getSecret', [...am_args($names, $fromSecretName), AM_FULL]), am_values(...));
    }

    /**
     * `callExternalApi`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API
     * are in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $url
     * @param string|null $method
     * @param int|null $timeout
     * @param mixed $body
     * @param array<string, mixed>|AmObject|null $queryParams
     * @param array<string, mixed>|AmObject|null $headers
     * @param string|null $id
     * @param list<DataProcess|array<string, mixed>>|null $preProcess
     * @param list<DataProcess|array<string, mixed>>|null $postProcess
     * @param array<string, mixed>|AmObject|null $pathParams
     * @param string|null $queryArrayFormat
     * @param string|null $bodyType
     * @param array<string, mixed>|AmObject|null $auth
     * @param string|null $responseType
     * @param mixed $download
     * @param mixed $followRedirects
     * @param mixed $retry
     * @param bool|null $throwOnError
     * @param bool|null $allowFailure
     * @param int|null $maxResponseSize
     * @param bool|null $onlyPublicAddresses
     * @param array<string, mixed> $other
     * @return ApiResponse<ExternalApiResponse>
     */
    public function callExternalApi(
        string|array|AmParams|AmObject|null $url = null,
        ?string $method = null,
        ?int $timeout = null,
        mixed $body = null,
        array|AmObject|null $queryParams = null,
        array|AmObject|null $headers = null,
        ?string $id = null,
        ?array $preProcess = null,
        ?array $postProcess = null,
        array|AmObject|null $pathParams = null,
        ?string $queryArrayFormat = null,
        ?string $bodyType = null,
        array|AmObject|null $auth = null,
        ?string $responseType = null,
        mixed $download = null,
        mixed $followRedirects = null,
        mixed $retry = null,
        ?bool $throwOnError = null,
        ?bool $allowFailure = null,
        ?int $maxResponseSize = null,
        ?bool $onlyPublicAddresses = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new CallExternalApi(
            $url, $method, $timeout, $body, $queryParams, $headers, $id, $preProcess, $postProcess, $pathParams,
            $queryArrayFormat, $bodyType, $auth, $responseType, $download, $followRedirects, $retry, $throwOnError,
            $allowFailure, $maxResponseSize, $onlyPublicAddresses, $other,
        );
        return ApiResponse::of($this->link->call('system.callExternalApi', [$asked, AM_FULL]), ExternalApiResponse::of(...));
    }

    /**
     * `callExternalApis`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API
     * are in it : they are not thrown.
     *
     * @param mixed $data
     * @return ApiResponse<list<mixed>>
     */
    public function callExternalApis(mixed $data): ApiResponse
    {
        return ApiResponse::of($this->link->call('system.callExternalApi', [$data, AM_FULL]), am_values(...));
    }

    /**
     * `getToken`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in
     * it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $u
     * @param string|null $p
     * @param string|null $name
     * @param string|null $refreshToken
     * @param int|null $expiresInSeconds
     * @param array<string, mixed> $other
     * @return ApiResponse<TokenResponse>
     */
    public function getToken(
        string|array|AmParams|AmObject|null $u = null,
        ?string $p = null,
        ?string $name = null,
        ?string $refreshToken = null,
        ?int $expiresInSeconds = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new GetToken(
            $u, $p, $name, $refreshToken, $expiresInSeconds, $other,
        );
        return ApiResponse::of($this->link->call('system.getToken', [$asked, AM_FULL]), TokenResponse::of(...));
    }

    /**
     * `getTokens`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in
     * it : they are not thrown.
     *
     * @param list<GetToken|array<string, mixed>> $data
     * @return ApiResponse<list<TokenResponse>>
     */
    public function getTokens(array $data): ApiResponse
    {
        $answered = $this->link->call('system.getToken', [$data, AM_FULL]);
        return ApiResponse::of($answered, static fn ($items) => am_listed($items, TokenResponse::of(...)));
    }

    /**
     * `executeQuery`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param mixed $query
     * @param string|null $database
     * @param string|null $collection
     * @param array<string, mixed>|AmObject|null $headers
     * @param array<string, mixed> $other
     * @return ApiResponse<mixed>
     */
    public function executeQuery(
        string|array|AmParams|AmObject|null $instance = null,
        mixed $query = null,
        ?string $database = null,
        ?string $collection = null,
        array|AmObject|null $headers = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new ExecuteQuery(
            $instance, $query, $database, $collection, $headers, $other,
        );
        return ApiResponse::of($this->link->call('system.executeQuery', [$asked, AM_FULL]));
    }

    /**
     * `getTableMeta`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed> $other
     * @return ApiResponse<list<TableMetaField>>
     */
    public function getTableMeta(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new GetTableMeta(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $other,
        );
        $answered = $this->link->call('system.getTableMeta', [$asked, AM_FULL]);
        return ApiResponse::of($answered, static fn ($items) => am_listed($items, TableMetaField::of(...)));
    }

    /**
     * `getTableMetas`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param list<GetTableMeta|array<string, mixed>> $data
     * @return ApiResponse<list<list<TableMetaField>>>
     */
    public function getTableMetas(array $data): ApiResponse
    {
        $answered = $this->link->call('system.getTableMeta', [$data, AM_FULL]);
        return ApiResponse::of($answered, static fn ($items) => am_listed($items, static fn ($items) => am_listed($items, TableMetaField::of(...))));
    }

    /**
     * `createIndexes`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param array<string, mixed>|AmParams|AmObject|null $keys
     * @param list<IndexDefinition|array<string, mixed>>|null $indexes
     * @param bool|null $ifNotExists
     * @param bool|null $continueOnError
     * @param bool|null $skipUnindexable
     * @param string|null $source
     * @param array<string, mixed> $other
     * @return ApiResponse<list<IndexOperationResult>>
     */
    public function createIndexes(
        array|AmParams|AmObject|null $keys = null,
        ?array $indexes = null,
        ?bool $ifNotExists = null,
        ?bool $continueOnError = null,
        ?bool $skipUnindexable = null,
        ?string $source = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new CreateIndexes(
            $keys, $indexes, $ifNotExists, $continueOnError, $skipUnindexable, $source, $other,
        );
        $answered = $this->link->call('system.createIndexes', [$asked, AM_FULL]);
        return ApiResponse::of($answered, static fn ($items) => am_listed($items, IndexOperationResult::of(...)));
    }

    /**
     * `dropIndexes`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param list<string>|null $indexes
     * @param bool|null $ifExists
     * @param bool|null $continueOnError
     * @param array<string, mixed> $other
     * @return ApiResponse<list<IndexOperationResult>>
     */
    public function dropIndexes(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?array $indexes = null,
        ?bool $ifExists = null,
        ?bool $continueOnError = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new DropIndexes(
            $instance, $database, $collection, $table, $indexes, $ifExists, $continueOnError, $other,
        );
        $answered = $this->link->call('system.dropIndexes', [$asked, AM_FULL]);
        return ApiResponse::of($answered, static fn ($items) => am_listed($items, IndexOperationResult::of(...)));
    }

    /**
     * `dropIndexesOfMany`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API
     * are in it : they are not thrown.
     *
     * @param list<DropIndexes|array<string, mixed>> $data
     * @return ApiResponse<list<IndexOperationResult>>
     */
    public function dropIndexesOfMany(array $data): ApiResponse
    {
        $answered = $this->link->call('system.dropIndexes', [$data, AM_FULL]);
        return ApiResponse::of($answered, static fn ($items) => am_listed($items, IndexOperationResult::of(...)));
    }

    /**
     * `getIndexes`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in
     * it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param array<string, mixed> $other
     * @return ApiResponse<list<IndexInfo>>
     */
    public function getIndexes(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new GetIndexes(
            $instance, $database, $collection, $table, $other,
        );
        $answered = $this->link->call('system.getIndexes', [$asked, AM_FULL]);
        return ApiResponse::of($answered, static fn ($items) => am_listed($items, IndexInfo::of(...)));
    }

    /**
     * `getIndexesOfMany`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API
     * are in it : they are not thrown.
     *
     * @param list<GetIndexes|array<string, mixed>> $data
     * @return ApiResponse<list<list<IndexInfo>>>
     */
    public function getIndexesOfMany(array $data): ApiResponse
    {
        $answered = $this->link->call('system.getIndexes', [$data, AM_FULL]);
        return ApiResponse::of($answered, static fn ($items) => am_listed($items, static fn ($items) => am_listed($items, IndexInfo::of(...))));
    }

    /**
     * `applyRecordedChanges`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the
     * API are in it : they are not thrown.
     *
     * @param array<string, mixed>|AmParams|AmObject|null $keys
     * @param list<array<string, mixed>|AmObject>|null $changes
     * @param bool|null $dryRun
     * @param string|null $script
     * @param array<string, mixed> $other
     * @return ApiResponse<list<RecordedChangeResult>>
     */
    public function applyRecordedChanges(
        array|AmParams|AmObject|null $keys = null,
        ?array $changes = null,
        ?bool $dryRun = null,
        ?string $script = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new ApplyRecordedChanges(
            $keys, $changes, $dryRun, $script, $other,
        );
        $answered = $this->link->call('system.applyRecordedChanges', [$asked, AM_FULL]);
        return ApiResponse::of($answered, static fn ($items) => am_listed($items, RecordedChangeResult::of(...)));
    }

    /**
     * `getLock`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in it
     * : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $name
     * @param int|float|null $ttlSeconds
     * @param int|float|null $waitSeconds
     * @param int|null $tries
     * @param int|null $retryDelayMs
     * @param int|null $maxHolders
     * @param string|null $token
     * @param bool|null $throwIfNotAcquired
     * @param array<string, mixed> $other
     * @return ApiResponse<Lock>
     */
    public function getLock(
        string|array|AmParams|AmObject|null $name = null,
        int|float|null $ttlSeconds = null,
        int|float|null $waitSeconds = null,
        ?int $tries = null,
        ?int $retryDelayMs = null,
        ?int $maxHolders = null,
        ?string $token = null,
        ?bool $throwIfNotAcquired = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new GetLock(
            $name, $ttlSeconds, $waitSeconds, $tries, $retryDelayMs, $maxHolders, $token, $throwIfNotAcquired,
            $other,
        );
        return ApiResponse::of($this->link->call('system.getLock', [$asked, AM_FULL]), Lock::of(...));
    }

    /**
     * `releaseLock`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param string $token
     * @return ApiResponse<bool>
     */
    public function releaseLock(string $token): ApiResponse
    {
        return ApiResponse::of($this->link->call('system.releaseLock', [$token, AM_FULL]), am_flag(...));
    }

    /**
     * `verifySignature`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API
     * are in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $secret
     * @param string|null $signature
     * @param string|null $payload
     * @param string|null $payloadEncoding
     * @param string|null $algorithm
     * @param mixed $timestamp
     * @param int|null $toleranceSeconds
     * @param array<string, mixed> $other
     * @return ApiResponse<bool>
     */
    public function verifySignature(
        string|array|AmParams|AmObject|null $secret = null,
        ?string $signature = null,
        ?string $payload = null,
        ?string $payloadEncoding = null,
        ?string $algorithm = null,
        mixed $timestamp = null,
        ?int $toleranceSeconds = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new VerifySignature(
            $secret, $signature, $payload, $payloadEncoding, $algorithm, $timestamp, $toleranceSeconds, $other,
        );
        return ApiResponse::of($this->link->call('system.verifySignature', [$asked, AM_FULL]), am_flag(...));
    }

    /**
     * `emitEvent`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in
     * it : they are not thrown.
     *
     * @param string $eventName
     * @param mixed $eventData
     * @param list<string>|null $executeListeners
     * @return ApiResponse<EmittedEvent>
     */
    public function emitEvent(
        string $eventName,
        mixed $eventData = null,
        ?array $executeListeners = null,
    ): ApiResponse
    {
        return ApiResponse::of($this->link->call('system.emitEvent', [...am_args($eventName, $eventData, $executeListeners), AM_FULL]), EmittedEvent::of(...));
    }

    /**
     * `emitEventWS`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param string $eventName
     * @param mixed $eventData
     * @return ApiResponse<int>
     */
    public function emitEventWS(string $eventName, mixed $eventData = null): ApiResponse
    {
        return ApiResponse::of($this->link->call('system.emitEventWS', [...am_args($eventName, $eventData), AM_FULL]), am_whole(...));
    }

    /**
     * `isValidDataForTable`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the
     * API are in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param mixed $data
     * @param string|null $sendingTo
     * @param array<string, mixed> $other
     * @return ApiResponse<list<ResponseError>>
     */
    public function isValidDataForTable(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        mixed $data = null,
        ?string $sendingTo = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new IsValidDataForTable(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $data, $sendingTo, $other,
        );
        $answered = $this->link->call('system.isValidDataForTable', [$asked, AM_FULL]);
        return ApiResponse::of($answered, static fn ($items) => am_listed($items, ResponseError::of(...)));
    }

    /**
     * `isValidDataForTables`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the
     * API are in it : they are not thrown.
     *
     * @param list<IsValidDataForTable|array<string, mixed>> $data
     * @return ApiResponse<list<list<ResponseError>>>
     */
    public function isValidDataForTables(array $data): ApiResponse
    {
        $answered = $this->link->call('system.isValidDataForTable', [$data, AM_FULL]);
        return ApiResponse::of($answered, static fn ($items) => am_listed($items, static fn ($items) => am_listed($items, ResponseError::of(...))));
    }

    /**
     * `isValidDataForCustomAPI`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of
     * the API are in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $name
     * @param mixed $data
     * @param string|null $type
     * @param array<string, mixed> $other
     * @return ApiResponse<list<ResponseError>>
     */
    public function isValidDataForCustomAPI(
        string|array|AmParams|AmObject|null $name = null,
        mixed $data = null,
        ?string $type = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new IsValidDataForCustomAPI(
            $name, $data, $type, $other,
        );
        $answered = $this->link->call('system.isValidDataForCustomAPI', [$asked, AM_FULL]);
        return ApiResponse::of($answered, static fn ($items) => am_listed($items, ResponseError::of(...)));
    }

    /**
     * `isValidDataForCustomAPIs`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of
     * the API are in it : they are not thrown.
     *
     * @param list<IsValidDataForCustomAPI|array<string, mixed>> $data
     * @return ApiResponse<list<list<ResponseError>>>
     */
    public function isValidDataForCustomAPIs(array $data): ApiResponse
    {
        $answered = $this->link->call('system.isValidDataForCustomAPI', [$data, AM_FULL]);
        return ApiResponse::of($answered, static fn ($items) => am_listed($items, static fn ($items) => am_listed($items, ResponseError::of(...))));
    }

    /**
     * `isValidConnectionString`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of
     * the API are in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $connectionString
     * @param string|null $instanceType
     * @param array<string, mixed> $other
     * @return ApiResponse<Checked>
     */
    public function isValidConnectionString(
        string|array|AmParams|AmObject|null $connectionString = null,
        ?string $instanceType = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new IsValidConnectionString(
            $connectionString, $instanceType, $other,
        );
        return ApiResponse::of($this->link->call('system.isValidConnectionString', [$asked, AM_FULL]), Checked::of(...));
    }

    /**
     * `isValidConnectionStrings`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of
     * the API are in it : they are not thrown.
     *
     * @param list<IsValidConnectionString|array<string, mixed>> $data
     * @return ApiResponse<list<Checked>>
     */
    public function isValidConnectionStrings(array $data): ApiResponse
    {
        $answered = $this->link->call('system.isValidConnectionString', [$data, AM_FULL]);
        return ApiResponse::of($answered, static fn ($items) => am_listed($items, Checked::of(...)));
    }
}

/**
 * `$g->sys->cache` : Your own keys in Redis (getKey, setKey, removeKey) and the resets of the cached answers of
 * APIs.
 */
final class AmCache extends AmPart
{
    protected const PATH = '$g->sys->cache';

    /** The same calls, each with its whole answer : `success`, `statusCode`, `data`, `errors`… */
    public readonly AmCacheFull $full;

    public function __construct(AmLink $link)
    {
        parent::__construct($link);
        $this->full = new AmCacheFull($link);
    }

    /**
     * The value of a key, a string (an object you stored is its text of JSON), `null` when it is not there.
     *
     * @param string $name
     * @return string|null
     */
    public function getKey(string $name): ?string
    {
        return am_text_or_null($this->link->call('cache.getKey', [$name]));
    }

    /**
     * The values of several keys, in the same order : nothing for a key which is not there.
     *
     * @param list<string> $names
     * @return list<mixed>
     */
    public function getKeys(array $names): array
    {
        return am_values($this->link->call('cache.getKey', [$names]));
    }

    /**
     * Writes a key : the value is a string (an object as its text of JSON), `ttlSeconds` the seconds before it
     * expires. Returns the answer of Redis.
     *
     * @param string $name
     * @param string $value
     * @param int|null $ttlSeconds
     * @return mixed
     */
    public function setKey(string $name, string $value, ?int $ttlSeconds = null): mixed
    {
        return $this->link->call('cache.setKey', am_args($name, $value, $ttlSeconds));
    }

    /**
     * Writes several keys : each with its `key`, its `value`, its `ttl` in seconds, and `NX` (only when the key
     * does not exist yet) together with a ttl.
     *
     * @param list<SetKey|array<string, mixed>> $items
     * @return mixed
     */
    public function setKeys(array $items): mixed
    {
        return $this->link->call('cache.setKey', [$items]);
    }

    /**
     * Removes keys. No wildcards. Returns true.
     *
     * @param string $name
     * @return bool
     */
    public function removeKey(string $name): bool
    {
        return am_flag($this->link->call('cache.removeKey', [$name]));
    }

    /**
     * Removes several keys. No wildcards. Gives true.
     *
     * @param list<string> $names
     * @return bool
     */
    public function removeKeys(array $names): bool
    {
        return am_flag($this->link->call('cache.removeKey', [$names]));
    }

    /**
     * Removes the cached answers of the APIs of a table, of a database (no collection) or of an instance (no
     * database). Returns how many were removed, -1 for an unknown instance ; an array gives an array.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance Instance name. Required. Or every key
     *     at once, as the API takes them : an array, a ResetCacheDB.
     * @param string|null $database Database name.
     * @param string|null $collection Table or collection name. On PostgreSQL with its schema : "public.orders".
     * @param string|null $table Same as collection.
     * @param bool|null $noCycle If true, it will not throw cycle error.
     *     true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     *     themselves.
     *     false = Default in Events & pre hooks & post hooks.
     *     If utility class is called from default true category like custom API, it is true, otherwise false.
     * @param bool|null $skipHookRunning Default: true, If true, it will skip pre hook & post hook running.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return int
     */
    public function resetCacheDB(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array $other = [],
    ): int
    {
        $asked = new ResetCacheDB(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $other,
        );
        return am_whole($this->link->call('cache.resetCacheDB', [$asked]));
    }

    /**
     * resetCacheDB for several tables : how many answers were removed for each, in the same order.
     *
     * @param list<ResetCacheDB|array<string, mixed>> $params
     * @return list<int>
     */
    public function resetCacheDBs(array $params): array
    {
        $answered = $this->link->call('cache.resetCacheDB', [$params]);
        return am_listed($answered, am_whole(...));
    }

    /**
     * Removes the cached answers of a custom API, by the name of its settings. Returns how many were removed, -1
     * for an unknown name.
     *
     * @param string $name
     * @return int
     */
    public function resetCacheCustomApis(string $name): int
    {
        return am_whole($this->link->call('cache.resetCacheCustomApis', [$name]));
    }

    /**
     * Removes the cached answers of a system API, by its name. Returns how many were removed, -1 for an unknown
     * name.
     *
     * @param string $name
     * @return int
     */
    public function resetCacheSystemApis(string $name): int
    {
        return am_whole($this->link->call('cache.resetCacheSystemApis', [$name]));
    }
}

/** `$g->sys->cache->full` : the calls of `$g->sys->cache`, each with its whole answer (`ApiResponse`). */
final class AmCacheFull extends AmPart
{
    protected const PATH = '$g->sys->cache->full';

    /**
     * `getKey`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in it
     * : they are not thrown.
     *
     * @param string $name
     * @return ApiResponse<string|null>
     */
    public function getKey(string $name): ApiResponse
    {
        return ApiResponse::of($this->link->call('cache.getKey', [$name, AM_FULL]), am_text_or_null(...));
    }

    /**
     * `getKeys`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in it
     * : they are not thrown.
     *
     * @param list<string> $names
     * @return ApiResponse<list<mixed>>
     */
    public function getKeys(array $names): ApiResponse
    {
        return ApiResponse::of($this->link->call('cache.getKey', [$names, AM_FULL]), am_values(...));
    }

    /**
     * `setKey`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in it
     * : they are not thrown.
     *
     * @param string $name
     * @param string $value
     * @param int|null $ttlSeconds
     * @return ApiResponse<mixed>
     */
    public function setKey(string $name, string $value, ?int $ttlSeconds = null): ApiResponse
    {
        return ApiResponse::of($this->link->call('cache.setKey', [...am_args($name, $value, $ttlSeconds), AM_FULL]));
    }

    /**
     * `removeKey`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in
     * it : they are not thrown.
     *
     * @param string $name
     * @return ApiResponse<bool>
     */
    public function removeKey(string $name): ApiResponse
    {
        return ApiResponse::of($this->link->call('cache.removeKey', [$name, AM_FULL]), am_flag(...));
    }

    /**
     * `removeKeys`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are in
     * it : they are not thrown.
     *
     * @param list<string> $names
     * @return ApiResponse<bool>
     */
    public function removeKeys(array $names): ApiResponse
    {
        return ApiResponse::of($this->link->call('cache.removeKey', [$names, AM_FULL]), am_flag(...));
    }

    /**
     * `resetCacheDB`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $instance
     * @param string|null $database
     * @param string|null $collection
     * @param string|null $table
     * @param bool|null $noCycle
     * @param bool|null $skipHookRunning
     * @param array<string, mixed> $other
     * @return ApiResponse<int>
     */
    public function resetCacheDB(
        string|array|AmParams|AmObject|null $instance = null,
        ?string $database = null,
        ?string $collection = null,
        ?string $table = null,
        ?bool $noCycle = null,
        ?bool $skipHookRunning = null,
        array $other = [],
    ): ApiResponse
    {
        $asked = new ResetCacheDB(
            $instance, $database, $collection, $table, $noCycle, $skipHookRunning, $other,
        );
        return ApiResponse::of($this->link->call('cache.resetCacheDB', [$asked, AM_FULL]), am_whole(...));
    }

    /**
     * `resetCacheDBs`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the API are
     * in it : they are not thrown.
     *
     * @param list<ResetCacheDB|array<string, mixed>> $params
     * @return ApiResponse<list<int>>
     */
    public function resetCacheDBs(array $params): ApiResponse
    {
        $answered = $this->link->call('cache.resetCacheDB', [$params, AM_FULL]);
        return ApiResponse::of($answered, static fn ($items) => am_listed($items, am_whole(...)));
    }

    /**
     * `resetCacheCustomApis`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the
     * API are in it : they are not thrown.
     *
     * @param string $name
     * @return ApiResponse<int>
     */
    public function resetCacheCustomApis(string $name): ApiResponse
    {
        return ApiResponse::of($this->link->call('cache.resetCacheCustomApis', [$name, AM_FULL]), am_whole(...));
    }

    /**
     * `resetCacheSystemApis`, with its whole answer : `success`, `statusCode`, `data`, `errors`… The errors of the
     * API are in it : they are not thrown.
     *
     * @param string $name
     * @return ApiResponse<int>
     */
    public function resetCacheSystemApis(string $name): ApiResponse
    {
        return ApiResponse::of($this->link->call('cache.resetCacheSystemApis', [$name, AM_FULL]), am_whole(...));
    }
}

/** `$g->sys->test` : Helpers of the test cases. Only available while a test case runs. */
final class AmTest extends AmPart
{
    protected const PATH = '$g->sys->test';

    /**
     * Runs a custom API of this account here, in the process of the test, with the mocks of the test in effect for
     * every `g.sys` call the API makes. Returns what the API returned. The errors it throws are thrown here. The
     * pre and post hooks of the API are not run : this is the code of the API alone. With `getFullResponse` true :
     * `{ data, statusCode, headers, logs, warnings, shared }`.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $name Name of the custom API. Required. Or
     *     every key at once, as the API takes them : an array, a RunCustomApi.
     * @param string|null $version Version of the API to run (`version` or `name` of the version). Default : the
     *     code the API serves now.
     * @param mixed $body The body of the request the API is run with.
     * @param mixed $query Its query parameters.
     * @param mixed $params Path parameters of the API.
     * @param array<string, mixed>|AmObject|null $headers Its headers.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return mixed
     */
    public function runCustomApi(
        string|array|AmParams|AmObject|null $name = null,
        ?string $version = null,
        mixed $body = null,
        mixed $query = null,
        mixed $params = null,
        array|AmObject|null $headers = null,
        array $other = [],
    ): mixed
    {
        $asked = new RunCustomApi(
            $name, $version, $body, $query, $params, $headers, $other,
        );
        return $this->link->call('test.runCustomApi', [$asked]);
    }

    /**
     * runCustomApi with the whole answer of the API : its `data`, `statusCode`, `headers`, `logs`, `warnings` and
     * `shared`.
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $name Name of the custom API. Required. Or
     *     every key at once, as the API takes them : an array, a RunCustomApi.
     * @param string|null $version Version of the API to run (`version` or `name` of the version). Default : the
     *     code the API serves now.
     * @param mixed $body The body of the request the API is run with.
     * @param mixed $query Its query parameters.
     * @param mixed $params Path parameters of the API.
     * @param array<string, mixed>|AmObject|null $headers Its headers.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     * @return RunCustomApiResponse
     */
    public function runCustomApiFull(
        string|array|AmParams|AmObject|null $name = null,
        ?string $version = null,
        mixed $body = null,
        mixed $query = null,
        mixed $params = null,
        array|AmObject|null $headers = null,
        array $other = [],
    ): RunCustomApiResponse
    {
        $asked = new RunCustomApi(
            $name, $version, $body, $query, $params, $headers, $other,
        );
        return RunCustomApiResponse::of($this->link->call('test.runCustomApi', [$asked, true]));
    }

    /**
     * Adds one or more mocks for the rest of the small test. They win over the mocks of the test case document. A
     * mock answers with a value, with errors (`error`), or with a function of the arguments of the call, as many
     * times as it says (`times`).
     *
     * @param string|array<string, mixed>|AmParams|AmObject|null $method The mocked call : the id of the API
     *     (`SCHEMA_GET_ALL`) or its name in code (`g.sys.db.getAll`, `db.getAll`). Required. Or every key at once,
     *     as the API takes them : an array, a Mock.
     * @param mixed $when When the mock applies : one entry per argument of the call, in order. An object
     *     matches an argument which has (at least) the same keys with the same values, at any depth, a string, a
     *     number or a boolean must be equal, a function is called with the argument and must return true. No `when`
     *     : the mock answers every call of the method.
     * @param mixed $returns The answer : a value, or a function called with the arguments of the call : what it
     *     returns is the answer, what it throws the failure of the call.
     * @param mixed $error The call fails with these errors instead, as the API would fail : a text (the
     *     message), an error `{ message, code }`, a list of errors, or `true`. An error without a `code` has 500.
     * @param int|null $times The mock answers this many calls, then the next mock (or the real API) answers. No
     *     `times` : every call.
     * @param array<string, mixed> $other Any other key the API takes, as it is : a key which has no argument
     *     here.
     */
    public function mock(
        string|array|AmParams|AmObject|null $method = null,
        mixed $when = null,
        mixed $returns = null,
        mixed $error = null,
        ?int $times = null,
        array $other = [],
    ): void
    {
        $asked = new Mock(
            $method, $when, $returns, $error, $times, $other,
        );
        $this->link->call('test.mock', [$asked]);
    }

    /**
     * Adds several mocks for the rest of the small test.
     *
     * @param list<Mock|array<string, mixed>> $mocks
     */
    public function mocks(array $mocks): void
    {
        $this->link->call('test.mock', [$mocks]);
    }

    /**
     * Removes the mocks of `method` for the rest of the small test, or every mock when no method is given.
     *
     * @param string|null $method
     */
    public function clearMocks(?string $method = null): void
    {
        $this->link->call('test.clearMocks', am_args($method));
    }

    /**
     * The calls the mocks answered so far in this small test, optionally only those of `method`.
     *
     * @param string|null $method
     * @return list<MockCall>
     */
    public function calls(?string $method = null): array
    {
        $answered = $this->link->call('test.calls', am_args($method));
        return am_listed($answered, MockCall::of(...));
    }
}

/** The classes of this file the code of an account names which start with `Am` : the others are found as they are. */
const AM_TYPED_CLASSES = [
    'AmRequest', 'AmResponse', 'AmDb', 'AmDbFull', 'AmGen', 'AmGenFull', 'AmSystem', 'AmSystemFull', 'AmCache',
    'AmCacheFull', 'AmTest',
];
