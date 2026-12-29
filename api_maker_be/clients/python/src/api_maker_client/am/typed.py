"""The typed calls of `g` : what each call of `g.sys` takes and answers, the request and the answer, with the types of
Python. Written from types.ts : do not edit.
"""

from __future__ import annotations

from typing import Any, Awaitable, Callable, Generic, Mapping, Sequence, cast

from .base import (
    FULL,
    Given,
    Link,
    Obj,
    Params,
    Part,
    Row,
    Saved,
    T,
    anything as _anything,
    args as _args,
    flag as _flag,
    flag_or_none as _flag_or_none,
    listed as _listed,
    nothing as _nothing,
    number as _number,
    number_or_none as _number_or_none,
    object_of as _object,
    row as _row,
    text as _text,
    text_or_none as _text_or_none,
    texts as _texts,
    values as _values,
    whole as _whole,
    whole_or_none as _whole_or_none,
)

# ───────────────────────────────────────── what the calls take ─────────────────────────────────────────


class GetAll(Params):
    """What `get_all` and `get_all_by_stream` take : the table, and which of its rows.

        GetAll("mongodb", "shop", "products")
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        skip: int | None = None,
        limit: int | None = None,
        sort: Any = None,
        select: Any = None,
        deep: Any = None,
        get_total_count: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a `GetAll`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            find: The filter : a value per column, MongoDB operators ($gte, $in, $or...), dotted keys for
                related tables.
            skip: Rows to leave out first.
            limit: At most this many rows.
            sort: "-last_update,first_name" (- for descending), or `{ last_update: -1 }`.
            select: "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
            deep: Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers'
                }]`.
            get_total_count: true : the full response holds `total_count`, the rows `find` matches before skip
                and limit.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("table", table)
        self._put("noCycle", no_cycle)
        self._put("skipHookRunning", skip_hook_running)
        self._put("headers", headers)
        self._under("queryParams", "find", find)
        self._under("queryParams", "skip", skip)
        self._under("queryParams", "limit", limit)
        self._under("queryParams", "sort", sort)
        self._under("queryParams", "select", select)
        self._under("queryParams", "deep", deep)
        self._under("queryParams", "getTotalCount", get_total_count)
        self._more(other)


class GetById(Params):
    """What `get_by_id` takes : the table, and the id of the row.

        GetById("mongodb", "shop", "products", 1)
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        select: Any = None,
        deep: Any = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `GetById`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            id: Value of the primary key, or of the column `primary_key`. Required.
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            primary_key: Another column to find the row by.
            select: "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
            deep: Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers'
                }]`.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("table", table)
        self._put("noCycle", no_cycle)
        self._put("skipHookRunning", skip_hook_running)
        self._put("headers", headers)
        self._put("id", id)
        self._put("primaryKey", primary_key)
        self._put("select", select)
        self._put("deep", deep)
        self._more(other)


class Save(Params):
    """What `save_single_or_multiple` and `master_save` take : the table, and the row or the rows to save.

        Save("mongodb", "shop", "products", {"name": "Pen"})
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        save_data: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        skip_concurrency_control: bool | None = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a `Save`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            save_data: The row to save (an object), or the rows (an array).
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            skip_concurrency_control: Default true, if true, it will allow update by id & replace by id & master
                save without version field and it will not throw error when version is different.
            return_data: Default true : the saved rows are returned. false : only `{ savedRowsCount }`, and the
                rows are not read back.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("table", table)
        self._put("noCycle", no_cycle)
        self._put("skipHookRunning", skip_hook_running)
        self._put("headers", headers)
        self._put("saveData", save_data)
        self._put("skipConcurrencyControl", skip_concurrency_control)
        self._put("returnData", return_data)
        self._more(other)


class Query(Params):
    """What `query` and `query_by_stream` take : the table, and which of its rows.

        Query("mongodb", "shop", "products")
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        sort: Any = None,
        skip: int | None = None,
        limit: int | None = None,
        select: Any = None,
        deep: Any = None,
        group_by: Any = None,
        get_total_count: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a `Query`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            find: The filter : a value per column, MongoDB operators ($gte, $in, $or...), dotted keys for
                related tables.
            sort: "-last_update,first_name" (- for descending), or `{ last_update: -1 }`.
            skip: Rows to leave out first.
            limit: At most this many rows.
            select: "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
            deep: Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers'
                }]`.
            group_by: SQL databases : the columns the rows are grouped by.
            get_total_count: true : the full response holds `total_count`, the rows `find` matches before skip
                and limit.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("table", table)
        self._put("noCycle", no_cycle)
        self._put("skipHookRunning", skip_hook_running)
        self._put("headers", headers)
        self._put("find", find)
        self._put("sort", sort)
        self._put("skip", skip)
        self._put("limit", limit)
        self._put("select", select)
        self._put("deep", deep)
        self._put("groupBy", group_by)
        self._put("getTotalCount", get_total_count)
        self._more(other)


class Count(Params):
    """What `count` takes : the table, and which of its rows are counted.

        Count("mongodb", "shop", "products")
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a `Count`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            find: The rows to count. Without it, the whole table.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("table", table)
        self._put("noCycle", no_cycle)
        self._put("skipHookRunning", skip_hook_running)
        self._put("headers", headers)
        self._put("find", find)
        self._more(other)


class UpdateById(Params):
    """What `update_by_id` and `replace_by_id` take : the table, the id of the row and its new values.

        UpdateById("mongodb", "shop", "products", 1)
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        update_data: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        upsert: bool | None = None,
        return_document: str | None = None,
        select: Any = None,
        deep: Any = None,
        throw_error_if_record_not_found: bool | None = None,
        skip_concurrency_control: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `UpdateById`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            id: Value of the primary key, or of the column `primary_key`.
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            update_data: The columns to change (update by id), or the whole new row (replace by id).
            primary_key: Another column to find the row by.
            upsert: true : inserts the row when there is none with this id.
            return_document: 'before' : answer with the row as it was before the change. 'after' by default.
            select: "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
            deep: Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers'
                }]`.
            throw_error_if_record_not_found: System will throw when record not found for the operation
            skip_concurrency_control: Default true, if true, it will allow update by id & replace by id & master
                save without version field and it will not throw error when version is different.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("table", table)
        self._put("noCycle", no_cycle)
        self._put("skipHookRunning", skip_hook_running)
        self._put("headers", headers)
        self._put("id", id)
        self._put("updateData", update_data)
        self._put("primaryKey", primary_key)
        self._put("upsert", upsert)
        self._put("returnDocument", return_document)
        self._put("select", select)
        self._put("deep", deep)
        self._put("throwErrorIfRecordNotFound", throw_error_if_record_not_found)
        self._put("skipConcurrencyControl", skip_concurrency_control)
        self._more(other)


class UpdateMany(Params):
    """What `update_many` takes : the table, which of its rows change, and their new values.

        UpdateMany("mongodb", "shop", "products")
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        update_data: Any = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `UpdateMany`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            find: The rows to change. `{}` : every row. Required.
            update_data: The columns to change, with their new values. Required.
            return_data: Default false. true : `updated_rows` is returned too, the rows `find` matched as they
                are after the update.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("table", table)
        self._put("noCycle", no_cycle)
        self._put("skipHookRunning", skip_hook_running)
        self._put("headers", headers)
        self._put("find", find)
        self._put("updateData", update_data)
        self._put("returnData", return_data)
        self._more(other)


class Aggregate(Params):
    """What `aggregate` takes : the collection, and the stages of the pipeline.

        Aggregate("mongodb", "shop", "products")
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        aggregate_query: Sequence[Mapping[str, Any]] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `Aggregate`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            aggregate_query: The pipeline, an array of stages : `[{ $match: { ... } }, { $group: { ... } }]`.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("table", table)
        self._put("noCycle", no_cycle)
        self._put("skipHookRunning", skip_hook_running)
        self._put("headers", headers)
        self._put("aggregateQuery", aggregate_query)
        self._more(other)


class RemoveById(Params):
    """What `remove_by_id` takes : the table, and the id of the row.

        RemoveById("mongodb", "shop", "products", 1)
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        select: Any = None,
        deep: Any = None,
        throw_error_if_record_not_found: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `RemoveById`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            id: Value of the primary key, or of the column `primary_key`.
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            primary_key: Another column to find the row by.
            select: "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
            deep: Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers'
                }]`.
            throw_error_if_record_not_found: System will throw when record not found for the operation
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("table", table)
        self._put("noCycle", no_cycle)
        self._put("skipHookRunning", skip_hook_running)
        self._put("headers", headers)
        self._put("id", id)
        self._put("primaryKey", primary_key)
        self._put("select", select)
        self._put("deep", deep)
        self._put("throwErrorIfRecordNotFound", throw_error_if_record_not_found)
        self._more(other)


class RemoveByQuery(Params):
    """What `remove_by_query` takes : the table, and which of its rows are removed.

        RemoveByQuery("mongodb", "shop", "products")
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `RemoveByQuery`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            find: The rows to remove. Without it, or with `{}`, every row of the table.
            return_data: Default false : only `deleted_rows_count` is returned. true : `deleted_rows` and `ids`
                too, the rows read before they go.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("table", table)
        self._put("noCycle", no_cycle)
        self._put("skipHookRunning", skip_hook_running)
        self._put("headers", headers)
        self._put("find", find)
        self._put("returnData", return_data)
        self._more(other)


class Distinct(Params):
    """What `distinct` and `distinct_query` take : the table, and the column whose values are asked for.

        Distinct("mongodb", "shop", "products", "category")
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        distinct_field: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        order: Any = None,
        find: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `Distinct`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            distinct_field: The column, or the columns of a combination : "first_name,pincode". Required.
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            order: 'asc' (default) or 'desc', one per column : "asc,desc". Also 1 / -1, true / false.
            find: The rows to look at (distinct_query).
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("table", table)
        self._put("noCycle", no_cycle)
        self._put("skipHookRunning", skip_hook_running)
        self._put("headers", headers)
        self._put("distinctField", distinct_field)
        self._put("order", order)
        self._put("find", find)
        self._more(other)


class ArrayOperations(Params):
    """What `array_operations` takes : the collection, which of its rows change, and what is done to their lists.

        ArrayOperations("mongodb", "shop", "products")
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        select: Any = None,
        operations: Sequence[ArrayOperation | Mapping[str, Any]] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `ArrayOperations`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            find: The rows to change. Required.
            select: The fields of the rows to answer with. Not sent by g.sys.db.array_operations : its rows hold
                `_id` and the changed field.
            operations: Run one after the other, each on every row `find` matches. Required.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("table", table)
        self._put("noCycle", no_cycle)
        self._put("skipHookRunning", skip_hook_running)
        self._put("headers", headers)
        self._put("find", find)
        self._put("select", select)
        self._put("operations", operations)
        self._more(other)


class ArrayOperation(Params):
    """One change of a list of the rows `array_operations` changes.

        ArrayOperation("push", "tags")
    """

    __slots__ = ()

    def __init__(
        self,
        operation: str | Mapping[str, Any] | None = None,
        path: str | None = None,
        *,
        data_to_push: Sequence[Any] | None = None,
        query_to_remove: Any = None,
        data_to_pull: Sequence[Any] | None = None,
        direction: int | None = None,
        position: int | None = None,
        slice: int | None = None,
        sort: int | None = None,
        data_to_set: Any = None,
        array_filters: Sequence[Any] | None = None,
        upsert: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            operation: Type of array operation to perform. Or every key at once, as the API takes them : a dict,
                a `ArrayOperation`.
            path: Field path to the array being modified.
            data_to_push: Data to push into the array ($push operation).
            query_to_remove: Query to identify items to remove from array ($pull operation).
            data_to_pull: Array of items to remove from array ($pullAll operation).
            direction: Direction for pop operation. -1: Remove first element, 1: Remove last element.
            position: Position for inserting data in push operation. Used with $each operator when data_to_push
                is an array.
            slice: Number of elements to keep in array after push. Must be used with $each operator. Positive:
                Keep first N elements, Negative: Keep last N elements.
            sort: Sort order to apply after push. Must be used with $each operator.
            data_to_set: Object to be used with $set operator for updating array elements.
            array_filters: Array of filter objects for identifying specific array elements. Used with $set
                operator to conditionally update array items.
            upsert: When true and value not found in $set operation, inserts new value.
                Default : false
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("operation", operation)
        self._put("path", path)
        self._put("dataToPush", data_to_push)
        self._put("queryToRemove", query_to_remove)
        self._put("dataToPull", data_to_pull)
        self._put("direction", direction)
        self._put("position", position)
        self._put("slice", slice)
        self._put("sort", sort)
        self._put("dataToSet", data_to_set)
        self._put("arrayFilters", array_filters)
        self._put("upsert", upsert)
        self._more(other)


class DeepItem(Params):
    """One item of `deep` : the column whose id is replaced by the row it names.

        DeepItem("customer_id")
    """

    __slots__ = ()

    def __init__(
        self,
        s_key: str | Mapping[str, Any] | None = None,
        *,
        s_key_column_virtual_linker: str | None = None,
        t_instance: str | None = None,
        t_db: str | None = None,
        t_col: str | None = None,
        t_key: str | None = None,
        t_key_column_virtual_linker: str | None = None,
        deep: Any = None,
        select: Any = None,
        is_multiple: bool | None = None,
        find: Any = None,
        sort: Any = None,
        skip: int | None = None,
        limit: int | None = None,
        fetching_technique: str | None = None,
        fetching_technique_settings: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            s_key: The column of this table which holds the id of the related row (the source key). Required.
                Required. Or every key at once, as the API takes them : a dict, a `DeepItem`.
            s_key_column_virtual_linker: Source column for virtual field deep population. Specifies which column
                value is used to compare with t_key_column_virtual_linker in the target collection.
            t_instance: Instance of the related table. The one of this table when absent.
            t_db: Database of the related table. The one of this table when absent.
            t_col: The related table or collection. Not needed when the schema of `s_key` names it.
            t_key: The column of the related table to match. Its primary key when absent.
            t_key_column_virtual_linker: Column in target table that holds data linking to the current table.
            deep: Nested deep population configuration.
            select: Fields to select from the populated data.
            is_multiple: When true, populates as an array of objects; otherwise as a single object.
            find: Filter criteria for the populated data.
            sort: Sort order for the populated data.
            skip: Number of records to skip in the populated data. Note: Cannot be directly supported in queries
                because all IDs are fetched at once. Skip and limit are processed while setting multiple data.
            limit: Maximum number of records in the populated data. Note: Cannot be directly supported in
                queries because all IDs are fetched at once. Skip and limit are processed while setting multiple
                data.
            fetching_technique: Data fetching strategy for virtual fields (isVirtualField: true).
                - `chunk`: Fetches data in chunks from database (default method with chunk size = 1000)
                - `one_by_one`: Fetches nested data individually for each object (use when applying limit & skip
                with large datasets)
            fetching_technique_settings: Configuration options for the fetching technique. Only applicable when
                field has isVirtualField: true in schema.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("s_key", s_key)
        self._put("s_keyColumnVirtualLinker", s_key_column_virtual_linker)
        self._put("t_instance", t_instance)
        self._put("t_db", t_db)
        self._put("t_col", t_col)
        self._put("t_key", t_key)
        self._put("t_keyColumnVirtualLinker", t_key_column_virtual_linker)
        self._put("deep", deep)
        self._put("select", select)
        self._put("isMultiple", is_multiple)
        self._put("find", find)
        self._put("sort", sort)
        self._put("skip", skip)
        self._put("limit", limit)
        self._put("fetchingTechnique", fetching_technique)
        self._put("fetchingTechniqueSettings", fetching_technique_settings)
        self._more(other)


class CallExternalApi(Params):
    """What `call_external_api` takes : the request of HTTP to send.

        CallExternalApi("https://api.example.com/customers/42")
    """

    __slots__ = ()

    def __init__(
        self,
        url: str | Mapping[str, Any] | None = None,
        *,
        method: str | None = None,
        timeout: int | None = None,
        body: Any = None,
        query_params: Mapping[str, Any] | None = None,
        headers: Mapping[str, Any] | None = None,
        id: str | None = None,
        pre_process: Sequence[DataProcess | Mapping[str, Any]] | None = None,
        post_process: Sequence[DataProcess | Mapping[str, Any]] | None = None,
        path_params: Mapping[str, Any] | None = None,
        query_array_format: str | None = None,
        body_type: str | None = None,
        auth: Mapping[str, Any] | None = None,
        response_type: str | None = None,
        download: Any = None,
        follow_redirects: Any = None,
        retry: Any = None,
        throw_on_error: bool | None = None,
        allow_failure: bool | None = None,
        max_response_size: int | None = None,
        only_public_addresses: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            url: Target API endpoint URL. Required. Or every key at once, as the API takes them : a dict, a
                `CallExternalApi`.
            method: HTTP method for the request.
                Default : 'GET'
            timeout: Request timeout in milliseconds.
            body: Request body payload : an object or an array is sent as JSON, a text as it is. `body_type`
                sends it as a form, as a form of several parts with files, as XML or as bytes.
            query_params: URL query parameters.
            headers: HTTP request headers.
            id: Unique identifier for this API call (useful for referencing in pre/post processing).
            pre_process: Data transformations to apply before making the request.
            post_process: Data transformations to apply after receiving the response.
            path_params: Values for the placeholders of the URL : `{ id: 42 }` fills `:id` and `{id}` of
                'https://api.example.com/customers/:id'. Each value is written as a part of a path (`a/b` is
                `a%2Fb`).
            query_array_format: How a list of `query_params` is written : 'json' is `ids=[1,2]`, 'repeat' is
                `ids=1&ids=2`, 'brackets' is `ids[]=1&ids[]=2`, 'comma' is `ids=1,2`.
                Default : 'json'
            body_type: The form the body is sent in : 'json', 'form' (application/x-www-form-urlencoded),
                'multipart' (multipart/form-data : every key of the body is a field, and `{ file: 'reports/a.pdf' }`
                a file of the uploads folder), 'text', 'xml', or 'binary' (bytes, their Base64 text, or `{ file }`).
                Without it an object is sent as JSON, or as the form its `content-type` header names, and a text as
                it is.
            auth: Who asks : `{ type: 'basic', username, password }`, `{ type: 'bearer', token }`, `{ type:
                'apiKey', name, value, in: 'header' | 'query' }`, or `{ type: 'oauth2', tokenUrl, clientId,
                clientSecret, scope }`, whose token is asked for, kept until it ends and renewed when the API
                refuses it.
            response_type: How the body of the answer is given : 'auto' (JSON when it is JSON, else its text,
                and its bytes when it is no text), 'json' (anything else is an error), 'text', 'base64' (its bytes
                as Base64 text) or 'buffer' (its bytes).
                Default : 'auto'
            download: Saves the body of the answer as a file of the uploads folder, and answers with `file` :
                `true` for a place of its own, the place of the file ('reports/a.pdf'), a folder ('reports/'), or `{
                path, fileName }`. Redirects are followed. An answer whose status is not 200 to 299 is no file : it
                is given as any other answer.
            follow_redirects: Follows the redirects of the answer : `true` for 10 at most, or how many. Another
                server is not sent the `authorization` and `cookie` headers.
                Default : false
            retry: Sends the request again when it failed : how many times, or `{ count, delay, factor,
                maxDelay, statusCodes, onNetworkError }`. The statuses 408, 429, 500, 502, 503 and 504 are tried
                again, and a request which got no answer ; a `Retry-After` header of the answer is waited for.
            throw_on_error: Throws when the status of the answer is 400 or above : the error has the status as
                its `code`, and the `status_code`, the `headers` and the `body` of the answer.
                Default : false
            allow_failure: The call may fail : a failure is not thrown, the answer has `ok: false` and the
                `error`, and the calls after it run.
                Default : false
            max_response_size: The most bytes of the answer : 64 MB when it is not given, 2 GB for a `download`.
            only_public_addresses: The address has to be on the internet : for one somebody typed (a webhook, a
                domain). The server looks it up once and refuses it when it leads to the machine itself, to a
                private network or to the metadata of a cloud, and so does each redirect which is followed. The
                error says no more than that.
                Default : false
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("url", url)
        self._put("method", method)
        self._put("timeout", timeout)
        self._put("body", body)
        self._put("queryParams", query_params)
        self._put("headers", headers)
        self._put("id", id)
        self._put("preProcess", pre_process)
        self._put("postProcess", post_process)
        self._put("pathParams", path_params)
        self._put("queryArrayFormat", query_array_format)
        self._put("bodyType", body_type)
        self._put("auth", auth)
        self._put("responseType", response_type)
        self._put("download", download)
        self._put("followRedirects", follow_redirects)
        self._put("retry", retry)
        self._put("throwOnError", throw_on_error)
        self._put("allowFailure", allow_failure)
        self._put("maxResponseSize", max_response_size)
        self._put("onlyPublicAddresses", only_public_addresses)
        self._more(other)


class DataProcess(Params):
    """A value copied between the calls of `call_external_api`.

        DataProcess("saveApi.output.body.id", "setApi.body.customerId")
    """

    __slots__ = ()

    def __init__(
        self,
        from_: str | Mapping[str, Any] | None = None,
        to: str | None = None,
        *,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            from_: Source path for data extraction.
                Example : '1.resp.id' - Get 'id' from response of API call with id='1' Or every key at once, as the
                API takes them : a dict, a `DataProcess`.
            to: Destination path for data placement.
                Example : 'body.orderId' - Set 'orderId' in request body
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("from", from_)
        self._put("to", to)
        self._more(other)


class GetToken(Params):
    """What `get_token` takes : who asks for a token.

        GetToken("api_user", "its_password")
    """

    __slots__ = ()

    def __init__(
        self,
        u: str | Mapping[str, Any] | None = None,
        p: str | None = None,
        *,
        name: str | None = None,
        refresh_token: str | None = None,
        expires_in_seconds: int | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            u: Username. Or every key at once, as the API takes them : a dict, a `GetToken`.
            p: Password.
            name: Name of token generator
            refresh_token: Refresh token for obtaining a new access token without re-authenticating.
            expires_in_seconds: Token expiration time in seconds. Used to get only AM user token.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("u", u)
        self._put("name", name)
        self._put("p", p)
        self._put("refresh_token", refresh_token)
        self._put("expiresInSeconds", expires_in_seconds)
        self._more(other)


class ExecuteQuery(Params):
    """What `execute_query` takes : the instance, and the query of its database.

        ExecuteQuery("mongodb", "SELECT COUNT(*) AS orders FROM inventory.orders")
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        query: Any = None,
        *,
        database: str | None = None,
        collection: str | None = None,
        headers: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `ExecuteQuery`.
            query: You can give SQL query for SQL based databases.
                PostgreSQL = { text: "SELECT * FROM tasks WHERE owner = $1", values: [owner] } keeps the values
                apart from the SQL.
                MongoDB = You can give object which will be passed in "command" function. ex:
                https://www.mongodb.com/docs/drivers/node/current/usage-examples/command/ Supported commands :
                https://www.mongodb.com/docs/v6.0/reference/command/ Required.
            database: Required on PostgreSQL and MongoDB.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("query", query)
        self._put("headers", headers)
        self._more(other)


class GetTableMeta(Params):
    """What `get_table_meta` takes : the table whose columns are asked for.

        GetTableMeta("mongodb", "shop", "products")
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `GetTableMeta`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("table", table)
        self._put("noCycle", no_cycle)
        self._put("skipHookRunning", skip_hook_running)
        self._more(other)


class CreateIndexes(Params):
    """What `create_indexes` takes : the indexes to create.

        CreateIndexes()
    """

    __slots__ = ()

    def __init__(
        self,
        keys: Mapping[str, Any] | None = None,
        *,
        indexes: Sequence[IndexDefinition | Mapping[str, Any]] | None = None,
        if_not_exists: bool | None = None,
        continue_on_error: bool | None = None,
        skip_unindexable: bool | None = None,
        source: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            keys: Every key at once, as the API takes them : a dict, a `CreateIndexes`.
            indexes: The indexes to create. Required.
            if_not_exists: Default true : an index which exists already (same name, or same fields) is reported
                as EXISTS, not created twice.
            continue_on_error: Default true : a failed index does not stop the others, its result says FAILED.
                False : the first failure throws.
            skip_unindexable: Default true : a field the database can not put in a plain index (TEXT, BLOB,
                JSON...) makes the index SKIPPED instead of FAILED.
            source: Who asks, for the index log : "MIGRATION_SCRIPT" from a migration script, "SYSTEM_API" when
                missing.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first(None, keys)
        self._put("indexes", indexes)
        self._put("ifNotExists", if_not_exists)
        self._put("continueOnError", continue_on_error)
        self._put("skipUnindexable", skip_unindexable)
        self._put("source", source)
        self._more(other)


class IndexDefinition(Params):
    """An index of `create_indexes`, in the words every database understands.

        IndexDefinition("mongodb", "shop", "products")
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        name: str | None = None,
        fields: Sequence[IndexField | Mapping[str, Any]] | None = None,
        unique: bool | None = None,
        where: Mapping[str, Any] | None = None,
        type: str | None = None,
        method: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `IndexDefinition`.
            database: Database name. Required.
            collection: Table or collection. On PostgreSQL with its schema : "public.orders".
            table: Same as collection, for those who think in tables.
            name: Given to the index. When missing a deterministic one is built from the table and the fields.
            fields: The columns of the index, in their order. Required.
            unique: true : no two rows may hold the same values in the columns of the index.
            where: The rows the index holds, when it does not hold them all : columns with the values they have,
                joined by and. "One open operation per environment" is a unique index on the environment with {
                state: 'OPEN' }. Compared with $eq, $ne, $gt, $gte, $lt, $lte, $in and $exists ; null is a column
                without a value. MongoDB and PostgreSQL keep it for every index, MySQL and MariaDB for a unique one.
            type: Kind of index of the database : MySQL and MariaDB FULLTEXT or SPATIAL, PostgreSQL btree, hash,
                gist, gin, spgist or brin. A plain index when missing.
            method: MySQL and MariaDB only : BTREE or HASH.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("table", table)
        self._put("name", name)
        self._put("fields", fields)
        self._put("unique", unique)
        self._put("where", where)
        self._put("type", type)
        self._put("method", method)
        self._more(other)


class IndexField(Params):
    """A column of an index of `create_indexes`.

        IndexField("email")
    """

    __slots__ = ()

    def __init__(
        self,
        name: str | Mapping[str, Any] | None = None,
        *,
        order: str | None = None,
        nulls_first: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            name: Column of a table, or field of a collection ("address.city" reaches into a document on
                MongoDB). Required. Or every key at once, as the API takes them : a dict, a `IndexField`.
            order: ASC (when missing) or DESC ; HASHED and TEXT on MongoDB only.
            nulls_first: PostgreSQL only : NULLS FIRST instead of NULLS LAST.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("name", name)
        self._put("order", order)
        self._put("nullsFirst", nulls_first)
        self._more(other)


class DropIndexes(Params):
    """What `drop_indexes` takes : the table, and the names of its indexes to drop.

        DropIndexes("mongodb", "shop", "products")
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        indexes: Sequence[str] | None = None,
        if_exists: bool | None = None,
        continue_on_error: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `DropIndexes`.
            database: Database name. Required.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            indexes: Names of the indexes to drop. Required.
            if_exists: Default true : a missing index is reported as NOT_FOUND.
            continue_on_error: Default true.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("table", table)
        self._put("indexes", indexes)
        self._put("ifExists", if_exists)
        self._put("continueOnError", continue_on_error)
        self._more(other)


class GetIndexes(Params):
    """What `get_indexes` takes : the table whose indexes are asked for.

        GetIndexes("mongodb", "shop", "products")
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `GetIndexes`.
            database: Database name. Required.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("table", table)
        self._more(other)


class ApplyRecordedChanges(Params):
    """What `apply_recorded_changes` takes : the changes the panel recorded into the migration script.

        ApplyRecordedChanges()
    """

    __slots__ = ()

    def __init__(
        self,
        keys: Mapping[str, Any] | None = None,
        *,
        changes: Sequence[Mapping[str, Any]] | None = None,
        dry_run: bool | None = None,
        script: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            keys: Every key at once, as the API takes them : a dict, a `ApplyRecordedChanges`.
            changes: The CHANGES list of the script, in order. Required.
            dry_run: True : nothing runs, each change says whether it would (PENDING).
            script: The name of the script, kept in the log of this server.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first(None, keys)
        self._put("changes", changes)
        self._put("dryRun", dry_run)
        self._put("script", script)
        self._more(other)


class GetLock(Params):
    """What `get_lock` takes : the name of the lock, and how it is taken.

        GetLock("…")
    """

    __slots__ = ()

    def __init__(
        self,
        name: str | Mapping[str, Any] | None = None,
        *,
        ttl_seconds: float | None = None,
        wait_seconds: float | None = None,
        tries: int | None = None,
        retry_delay_ms: int | None = None,
        max_holders: int | None = None,
        token: str | None = None,
        throw_if_not_acquired: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            name: The name of the lock : any text of up to 256 characters, of your account only. Runs which ask
                for the same name share the lock, on every server. Required. Or every key at once, as the API takes
                them : a dict, a `GetLock`.
            ttl_seconds: The lock frees itself this many seconds after it was taken (or kept longer), even when
                the code which holds it never releases it : a crash, a timeout, a server which went away. 60 by
                default ; fractions allowed, up to 30 days.
            wait_seconds: How long to wait for the lock while others hold it, in seconds : 0 (the default)
                answers at once. A waiting call gets the lock as soon as it is released.
            tries: How many times to ask for the lock at most. Without wait_seconds : 1 by default ; with it, as
                many as the wait leaves room for.
            retry_delay_ms: The pause between two tries, in milliseconds : 100 by default. A release wakes a
                waiting call at once, whatever the pause.
            max_holders: How many runs may hold the lock at once : 1 by default (one at a time). With 3, three
                runs work at once and the fourth waits : a limit of how many call a service together.
            token: The token of a lock you hold : get_lock keeps that hold for ttl_seconds more, with the same
                token, and takes nothing else. A hold which ended is taken again when the lock is free.
            throw_if_not_acquired: Throw an error when the lock was not taken, instead of answering acquired
                false.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("name", name)
        self._put("ttlSeconds", ttl_seconds)
        self._put("waitSeconds", wait_seconds)
        self._put("tries", tries)
        self._put("retryDelayMs", retry_delay_ms)
        self._put("maxHolders", max_holders)
        self._put("token", token)
        self._put("throwIfNotAcquired", throw_if_not_acquired)
        self._more(other)


class VerifySignature(Params):
    """What `verify_signature` takes : the secret, what the caller signed, and the signature it sent.

        VerifySignature("…", "…")
    """

    __slots__ = ()

    def __init__(
        self,
        secret: str | Mapping[str, Any] | None = None,
        signature: str | None = None,
        *,
        payload: str | None = None,
        payload_encoding: str | None = None,
        algorithm: str | None = None,
        timestamp: Any = None,
        tolerance_seconds: int | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            secret: The secret you share with the caller. An empty one is an error : it would let everybody in.
                Required. Or every key at once, as the API takes them : a dict, a `VerifySignature`.
            signature: The signature as the caller sent it, in hex or in Base64. What stands before it
                (`sha256=`) is left out. Required.
            payload: What the caller signed : the body as it came, often with a time before it. Without it,
                `signature` is a shared key : compared with the secret itself.
            payload_encoding: 'utf8' (the default), or 'base64' for a payload like `g.req.raw_body`.
            algorithm: The hash of the HMAC : 'sha256' by default.
            timestamp: When the caller signed it (seconds or milliseconds since 1970, or a date), for a
                signature which counts for a while only. Sign it with the payload, else anybody can change it.
            tolerance_seconds: With `timestamp` : how old a signature may be. 300 by default.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("secret", secret)
        self._put("payload", payload)
        self._put("payloadEncoding", payload_encoding)
        self._put("signature", signature)
        self._put("algorithm", algorithm)
        self._put("timestamp", timestamp)
        self._put("toleranceSeconds", tolerance_seconds)
        self._more(other)


class IsValidDataForTable(Params):
    """What `is_valid_data_for_table` takes : the table, and the data its schema checks.

        IsValidDataForTable("mongodb", "shop", "products")
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        data: Any = None,
        sending_to: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `IsValidDataForTable`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            data: One object, or an array of objects : then one error list per object. Required.
            sending_to: 'SAVE' (default) : the required fields must be there. 'UPDATE' : only the fields present
                are checked.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("table", table)
        self._put("noCycle", no_cycle)
        self._put("skipHookRunning", skip_hook_running)
        self._put("data", data)
        self._put("sendingTo", sending_to)
        self._more(other)


class IsValidDataForCustomAPI(Params):
    """What `is_valid_data_for_custom_api` takes : the custom API, and the data its schema checks.

        IsValidDataForCustomAPI("orders")
    """

    __slots__ = ()

    def __init__(
        self,
        name: str | Mapping[str, Any] | None = None,
        *,
        data: Any = None,
        type: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            name: Name of the custom API. Required. Or every key at once, as the API takes them : a dict, a
                `IsValidDataForCustomAPI`.
            data: The data to check. Required.
            type: 'BODY' : against the schema of the body of the API. 'QUERY_PARAMS' : against the schema of its
                query params. Required.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("name", name)
        self._put("data", data)
        self._put("type", type)
        self._more(other)


class IsValidConnectionString(Params):
    """What `is_valid_connection_string` takes : the connection string to try, and the kind of its database.

        IsValidConnectionString("mongodb://localhost:27017", "MONGO_DB")
    """

    __slots__ = ()

    def __init__(
        self,
        connection_string: str | Mapping[str, Any] | None = None,
        instance_type: str | None = None,
        *,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            connection_string: The connection string to try. Required. Or every key at once, as the API takes
                them : a dict, a `IsValidConnectionString`.
            instance_type: The kind of its database : 'MONGO_DB', 'MYSQL_DB', 'MARIA_DB' or 'POSTGRE_SQL_DB'.
                Required.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("connectionString", connection_string)
        self._put("instanceType", instance_type)
        self._more(other)


class SetKey(Params):
    """One key `set_keys` writes.

        SetKey("captcha:42", "4821")
    """

    __slots__ = ()

    def __init__(
        self,
        key: str | Mapping[str, Any] | None = None,
        value: str | None = None,
        *,
        ttl: int | None = None,
        nx: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            key: The key. Required. Or every key at once, as the API takes them : a dict, a `SetKey`.
            value: Its value, a text.
            ttl: The seconds before the key expires.
            nx: true : the key is written only when it does not exist yet. Together with a ttl.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("key", key)
        self._put("value", value)
        self._put("ttl", ttl)
        self._put("NX", nx)
        self._more(other)


class ResetCacheDB(Params):
    """What `reset_cache_db` takes : the table, the database or the instance whose cached answers are removed.

        ResetCacheDB("mongodb", "shop", "products")
    """

    __slots__ = ()

    def __init__(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `ResetCacheDB`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("instance", instance)
        self._put("database", database)
        self._put("collection", collection)
        self._put("table", table)
        self._put("noCycle", no_cycle)
        self._put("skipHookRunning", skip_hook_running)
        self._more(other)


class RunCustomApi(Params):
    """What `run_custom_api` takes : the custom API, and the request it is run with.

        RunCustomApi("orders")
    """

    __slots__ = ()

    def __init__(
        self,
        name: str | Mapping[str, Any] | None = None,
        *,
        version: str | None = None,
        body: Any = None,
        query: Any = None,
        params: Any = None,
        headers: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            name: Name of the custom API. Required. Or every key at once, as the API takes them : a dict, a
                `RunCustomApi`.
            version: Version of the API to run (`version` or `name` of the version). Default : the code the API
                serves now.
            body: The body of the request the API is run with.
            query: Its query parameters.
            params: Path parameters of the API.
            headers: Its headers.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("name", name)
        self._put("version", version)
        self._put("body", body)
        self._put("query", query)
        self._put("params", params)
        self._put("headers", headers)
        self._more(other)


class Mock(Params):
    """A mock written in the code of a test case, next to the small test (`mocks: [...]`) or added while it runs
    (`g.sys.test.mock(...)`). It answers a `g.sys` call instead of the real API.

        Mock("db.getAll")
    """

    __slots__ = ()

    def __init__(
        self,
        method: str | Mapping[str, Any] | None = None,
        *,
        when: Any = None,
        returns: Any = None,
        error: Any = None,
        times: int | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Args:
            method: The mocked call : the id of the API (`SCHEMA_GET_ALL`) or its name in code
                (`g.sys.db.get_all`, `db.get_all`). Required. Or every key at once, as the API takes them : a dict,
                a `Mock`.
            when: When the mock applies : one entry per argument of the call, in order. An object matches an
                argument which has (at least) the same keys with the same values, at any depth, a string, a number
                or a boolean must be equal, a function is called with the argument and must return true. No `when` :
                the mock answers every call of the method.
            returns: The answer : a value, or a function called with the arguments of the call : what it returns
                is the answer, what it throws the failure of the call.
            error: The call fails with these errors instead, as the API would fail : a text (the message), an
                error `{ message, code }`, a list of errors, or `true`. An error without a `code` has 500.
            times: The mock answers this many calls, then the next mock (or the real API) answers. No `times` :
                every call.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        super().__init__()
        self._first("method", method)
        self._put("when", when)
        self._put("return", returns)
        self._put("error", error)
        self._put("times", times)
        self._more(other)


# ───────────────────────────────────────── what the calls answer ─────────────────────────────────────────


class ApiResponse(Given, Generic[T]):
    """The whole answer of a call : whether it succeeded, its data or its errors, its status code."""

    __slots__ = ()

    @property
    def data(self) -> T:
        """What the API answers."""
        return cast("T", self.get("data"))

    @property
    def total_count(self) -> int | None:
        """With get_total_count : the rows the filter matches, before skip and limit."""
        return _whole_or_none(self.get("totalCount"))

    @property
    def encrypted_data(self) -> str | None:
        """The answer encrypted, when the request asks for it (`x-am-get-encrypted-data`)."""
        return _text_or_none(self.get("encryptedData"))

    @property
    def errors(self) -> list[ResponseError]:
        """The errors of the call : it failed."""
        return _listed(ResponseError.of)(self.get("errors"))

    @property
    def logs(self) -> list[Any]:
        """The lines the code of the API logged."""
        return _values(self.get("logs"))

    @property
    def meta(self) -> Obj:
        """How the call ran : the time it took, who ran its code."""
        return _object(self.get("meta"))

    @property
    def stack_trace_errors(self) -> list[Any]:
        """The stack traces of the errors, where the API gives them."""
        return _values(self.get("stackTraceErrors"))

    @property
    def status_code(self) -> int:
        """The HTTP status code of the answer."""
        return _whole(self.get("statusCode"))

    @property
    def success(self) -> bool:
        """Whether the call succeeded."""
        return _flag(self.get("success"))

    @property
    def warnings(self) -> list[ResponseError]:
        """The warnings of the call : it succeeded, and has something to say."""
        return _listed(ResponseError.of)(self.get("warnings"))


class ResponseError(Given):
    """Error or warning details returned in API responses."""

    __slots__ = ()

    @property
    def type(self) -> str | None:
        """Error type classification."""
        return _text_or_none(self.get("type"))

    @property
    def field(self) -> str | None:
        """Field name where the error occurred."""
        return _text_or_none(self.get("field"))

    @property
    def message(self) -> str | None:
        """Human-readable error message."""
        return _text_or_none(self.get("message"))

    @property
    def action(self) -> str | None:
        """Suggested action to resolve the error or issue."""
        return _text_or_none(self.get("action"))

    @property
    def value(self) -> Any:
        """The actual value that caused the error."""
        return self.get("value")

    @property
    def code(self) -> int | None:
        """HTTP status code associated with this error."""
        return _whole_or_none(self.get("code"))

    @property
    def system_message(self) -> str | None:
        """System-generated technical error message."""
        return _text_or_none(self.get("systemMessage"))

    @property
    def data_index(self) -> int | None:
        """Array index where error occurred (for batch operations)."""
        return _whole_or_none(self.get("dataIndex"))

    @property
    def stack(self) -> Any:
        """Stack trace information (may be present for debugging)."""
        return self.get("stack")

    @property
    def api_call_sequence(self) -> list[str]:
        """Sequence of API calls leading to this error."""
        return _texts(self.get("apiCallSequence"))


class UpdateManyResult(Given):
    """What `update_many` answers."""

    __slots__ = ()

    @property
    def updated_rows_count(self) -> int:
        """When actual update operation happens, it has value greater than 0"""
        return _whole(self.get("updatedRowsCount"))

    @property
    def updated_rows(self) -> list[Row]:
        """With `return_data: true` : the rows `find` matched, as they are after the update."""
        return _values(self.get("updatedRows"))


class RemoveByQueryResult(Given):
    """What `remove_by_query` answers : how many rows were removed, and with `return_data` the rows themselves."""

    __slots__ = ()

    @property
    def deleted_rows(self) -> list[Row]:
        """With `return_data: true` : the removed rows, as they were."""
        return _values(self.get("deletedRows"))

    @property
    def deleted_rows_count(self) -> int:
        """How many rows were removed."""
        return _whole(self.get("deletedRowsCount"))

    @property
    def ids(self) -> list[Any]:
        """With `return_data: true` : their primary keys."""
        return _values(self.get("ids"))


class ExternalApiResponse(Given):
    """What `call_external_api` answers : the answer of the API it called."""

    __slots__ = ()

    @property
    def status_code(self) -> int:
        """The HTTP status code the API answered with."""
        return _whole(self.get("statusCode"))

    @property
    def headers(self) -> Obj:
        """The headers of its answer."""
        return _object(self.get("headers"))

    @property
    def body(self) -> Any:
        """The body of its answer, parsed when it is JSON. With `response_type` : its text, its Base64, or its
        bytes. `null` for a `download` which was saved.
        """
        return self.get("body")

    @property
    def ok(self) -> bool | None:
        """Whether the status says that the request went well : 200 to 299."""
        return _flag_or_none(self.get("ok"))

    @property
    def url(self) -> str | None:
        """The URL the answer came from, when redirects are followed (`follow_redirects`, `download`)."""
        return _text_or_none(self.get("url"))

    @property
    def redirected(self) -> bool | None:
        """Whether a redirect was followed on the way to the answer, when redirects are followed."""
        return _flag_or_none(self.get("redirected"))

    @property
    def attempts(self) -> int | None:
        """How many times the request was sent, when `retry` is asked for."""
        return _whole_or_none(self.get("attempts"))

    @property
    def file(self) -> Obj:
        """The file the body of the answer was saved as (`download`)."""
        return _object(self.get("file"))

    @property
    def error(self) -> ResponseError:
        """Why the call failed, for a call which may fail (`allow_failure`) : its `message`, and its `code` when it
        has one.
        """
        return ResponseError.of(self.get("error"))


class TokenResponse(Given):
    """Response structure for token generation API calls."""

    __slots__ = ()

    @property
    def token(self) -> str:
        """JWT authentication token."""
        return _text(self.get("token"))

    @property
    def refresh_token(self) -> str:
        """Refresh token for obtaining new access tokens."""
        return _text(self.get("refresh_token"))

    @property
    def expires_in(self) -> int:
        """Token expiration time."""
        return _whole(self.get("expires_in"))


class TableMetaField(Given):
    """A column of get_table_meta."""

    __slots__ = ()

    @property
    def name(self) -> str:
        """The column."""
        return _text(self.get("name"))

    @property
    def path(self) -> str | None:
        """Its path : 'address.city' for a nested MongoDB field."""
        return _text_or_none(self.get("path"))

    @property
    def type(self) -> Any:
        """Its type ('Number', 'String'...), or the types seen in the sample on MongoDB."""
        return self.get("type")

    @property
    def count(self) -> int | None:
        """MongoDB : in how many of the sampled documents the field is."""
        return _whole_or_none(self.get("count"))

    @property
    def has_duplicates(self) -> bool | None:
        """Whether a value appears twice in the sample."""
        return _flag_or_none(self.get("has_duplicates"))


class IndexOperationResult(Given):
    """What happened to one index of a create_indexes or drop_indexes call."""

    __slots__ = ()

    @property
    def instance(self) -> str:
        """Instance name."""
        return _text(self.get("instance"))

    @property
    def database(self) -> str:
        """Database name."""
        return _text(self.get("database"))

    @property
    def collection(self) -> str:
        """Table or collection name. On PostgreSQL with its schema : "public.orders"."""
        return _text(self.get("collection"))

    @property
    def name(self) -> str:
        """Name of the index."""
        return _text(self.get("name"))

    @property
    def fields(self) -> list[str]:
        """The columns of the index."""
        return _texts(self.get("fields"))

    @property
    def status(self) -> str:
        """CREATED, EXISTS, DROPPED, NOT_FOUND, SKIPPED or FAILED."""
        return _text(self.get("status"))

    @property
    def message(self) -> str | None:
        """The reason of a SKIPPED, the error of a FAILED, the name of the existing index of an EXISTS."""
        return _text_or_none(self.get("message"))


class IndexInfo(Given):
    """An index of a table or collection, the same shape on every database."""

    __slots__ = ()

    @property
    def name(self) -> str:
        """Name of the index."""
        return _text(self.get("name"))

    @property
    def key(self) -> Obj:
        """field -> 1 (ascending), -1 (descending), or the kind of key on MongoDB ("hashed", "text")."""
        return _object(self.get("key"))

    @property
    def unique(self) -> bool:
        """Whether no two rows may hold the same values in its columns."""
        return _flag(self.get("unique"))

    @property
    def method(self) -> str | None:
        """PostgreSQL : btree, hash, gin..."""
        return _text_or_none(self.get("method"))


class RecordedChangeResult(Given):
    """What became of a recorded change on this server."""

    __slots__ = ()

    @property
    def id(self) -> str:
        """The id of the change."""
        return _text(self.get("id"))

    @property
    def operation(self) -> str:
        """CREATE_TABLE, ALTER_TABLE..."""
        return _text(self.get("operation"))

    @property
    def summary(self) -> str:
        """What it does, in words."""
        return _text(self.get("summary"))

    @property
    def instance(self) -> str:
        """Instance name."""
        return _text(self.get("instance"))

    @property
    def database(self) -> str:
        """Database name."""
        return _text(self.get("database"))

    @property
    def table(self) -> str:
        """Same as collection."""
        return _text(self.get("table"))

    @property
    def status(self) -> str:
        """APPLIED (made by this run : new here, or made again because what it made was not there), ALREADY_APPLIED
        (nothing to do : there already), FAILED (see `message`), NOT_RUN (one before it failed) or PENDING (a dry
        run).
        """
        return _text(self.get("status"))

    @property
    def statements(self) -> int:
        """How many of its statements ran."""
        return _whole(self.get("statements"))

    @property
    def execution_time_ms(self) -> float:
        """How long it took."""
        return _number(self.get("executionTimeMS"))

    @property
    def message(self) -> str | None:
        """What failed ; what was made again, or found there already."""
        return _text_or_none(self.get("message"))


class Lock(Given):
    """What `get_lock` answers : whether the code holds the lock, and the token which says so."""

    __slots__ = ()

    @property
    def acquired(self) -> bool:
        """Whether your code holds the lock now."""
        return _flag(self.get("acquired"))

    @property
    def name(self) -> str:
        """The name of the lock."""
        return _text(self.get("name"))

    @property
    def token(self) -> str:
        """What says that your code holds the lock : give it to release_lock, or to get_lock to keep the lock
        longer. Empty when the lock was not taken.
        """
        return _text(self.get("token"))

    @property
    def expires_at(self) -> int:
        """When the hold ends, in milliseconds since 1970. When the lock was not taken : when the first hold of the
        others ends.
        """
        return _whole(self.get("expiresAt"))

    @property
    def ttl_seconds(self) -> float:
        """How long the lock is held, in seconds."""
        return _number(self.get("ttlSeconds"))

    @property
    def holders(self) -> int:
        """How many hold the lock now, your code among them when it took it."""
        return _whole(self.get("holders"))

    @property
    def max_holders(self) -> int:
        """How many may hold it at once."""
        return _whole(self.get("maxHolders"))

    @property
    def tries(self) -> int:
        """How many times it was asked for."""
        return _whole(self.get("tries"))

    @property
    def waited_ms(self) -> int:
        """How long the call waited for it, in milliseconds."""
        return _whole(self.get("waitedMs"))


class EmittedEvent(Given):
    """What `emit_event` answers : the event, with what each of its listeners returned."""

    __slots__ = ()

    @property
    def name(self) -> str:
        """Name of the event."""
        return _text(self.get("name"))

    @property
    def event_data(self) -> Any:
        """What the event carries : the `g.req.event_data` of its listeners."""
        return self.get("eventData")

    @property
    def execute_listeners(self) -> list[str]:
        """The listeners which were asked for. Every listener of the event ran when it is missing."""
        return _texts(self.get("executeListeners"))

    @property
    def output_arr(self) -> list[Row]:
        """What each listener returned."""
        return _values(self.get("outputArr"))

    @property
    def executed_events(self) -> Obj:
        """The events this one was emitted from : an event does not start itself again."""
        return _object(self.get("executedEvents"))


class Checked(Given):
    """What a check answers : whether it passed, and why it did not."""

    __slots__ = ()

    @property
    def success(self) -> bool:
        """Whether the check passed."""
        return _flag(self.get("success"))

    @property
    def data(self) -> bool:
        """The same, as the data of the answer."""
        return _flag(self.get("data"))

    @property
    def error(self) -> Any:
        """Why it did not pass."""
        return self.get("error")


class RunCustomApiResponse(Given):
    """The whole answer of a custom API a test runs."""

    __slots__ = ()

    @property
    def data(self) -> Any:
        """What the API returned."""
        return self.get("data")

    @property
    def status_code(self) -> int | None:
        """The status code its code set."""
        return _whole_or_none(self.get("statusCode"))

    @property
    def headers(self) -> Obj:
        """The headers its code set."""
        return _object(self.get("headers"))

    @property
    def logs(self) -> list[str]:
        """The lines its code logged."""
        return _texts(self.get("logs"))

    @property
    def warnings(self) -> list[Any]:
        """The warnings its code added."""
        return _values(self.get("warnings"))

    @property
    def shared(self) -> Any:
        """What its code left in `g.res.shared`."""
        return self.get("shared")


class MockCall(Given):
    """One call a mock answered, see `g.sys.test.calls()`."""

    __slots__ = ()

    @property
    def method(self) -> str:
        """Id of the API, e.g. `SCHEMA_GET_ALL`."""
        return _text(self.get("method"))

    @property
    def name(self) -> str:
        """Its name in code, e.g. `g.sys.db.get_all`."""
        return _text(self.get("name"))

    @property
    def args(self) -> list[Any]:
        """The arguments of the call."""
        return _values(self.get("args"))


def _full(read: Callable[[Any], Any]) -> Callable[[Any], Any]:
    """What reads the whole answer of a call : `read` reads its data."""

    def whole(answered: Any) -> ApiResponse[Any]:
        made: ApiResponse[Any] = ApiResponse.of(answered)
        made["data"] = read(made.get("data"))
        return made

    return whole


# ───────────────────────────────────────── the request and the answer ─────────────────────────────────────────


class Request(Obj):
    """Request context object containing all incoming request data."""

    __slots__ = ()

    @property
    def headers(self) -> Obj:
        """The request headers, names in lower case. A pre hook can change them for the rest of the call."""
        return cast("Obj", self.get("headers"))

    @headers.setter
    def headers(self, value: Any) -> None:
        self["headers"] = value

    @property
    def params(self) -> Obj:
        """The path parameters : instanceName, database, collection, id, primary_key..."""
        return cast("Obj", self.get("params"))

    @params.setter
    def params(self, value: Any) -> None:
        self["params"] = value

    @property
    def query(self) -> Obj:
        """The query parameters as an object. For the APIs of a table they are parsed already (find, select, sort,
        skip, limit, deep...), and a pre hook can change them : that is how row level security is done.
        """
        return cast("Obj", self.get("query"))

    @query.setter
    def query(self, value: Any) -> None:
        self["query"] = value

    @property
    def body(self) -> Obj:
        """The request body. A pre hook can change it."""
        return cast("Obj", self.get("body"))

    @body.setter
    def body(self, value: Any) -> None:
        self["body"] = value

    @property
    def event_data(self) -> Any:
        """The data of the event, in an event listener."""
        return self.get("eventData")

    @event_data.setter
    def event_data(self, value: Any) -> None:
        self["eventData"] = value

    @property
    def auth(self) -> Obj:
        """The opened tokens of the call : the API user, the person of a DB token generator, Google, AWS, Azure...
        """
        return cast("Obj", self.get("auth"))

    @auth.setter
    def auth(self, value: Any) -> None:
        self["auth"] = value

    @property
    def req_info(self) -> Obj:
        """Which API runs : its url, category, method, id and name."""
        return cast("Obj", self.get("reqInfo"))

    @req_info.setter
    def req_info(self, value: Any) -> None:
        self["reqInfo"] = value

    @property
    def scheduler(self) -> Obj:
        """In a scheduler : this run among the runs of the same moment. A scheduler which runs on every server (or
        in every runner) starts several runs at once : `worker` and `workers` give each its share of the work.
        Not there in other code.
        """
        return cast("Obj", self.get("scheduler"))

    @scheduler.setter
    def scheduler(self, value: Any) -> None:
        self["scheduler"] = value

    @property
    def is_api_request_from_user(self) -> bool:
        """Indicates whether the request originates from an actual end user. Will be `true` for direct user
        requests, `false` for internal code execution (e.g., custom API calls, AM UI operations).
        """
        return _flag(self.get("isApiRequestFromUser"))

    @is_api_request_from_user.setter
    def is_api_request_from_user(self, value: bool) -> None:
        self["isApiRequestFromUser"] = value

    @property
    def raw_body(self) -> str | None:
        """The body as it came, in Base64 : only for a custom API whose settings say `keepRawBody: true`."""
        return _text_or_none(self.get("rawBody"))

    @raw_body.setter
    def raw_body(self, value: str) -> None:
        self["rawBody"] = value


class Response(Obj):
    """Response context object for configuring API response data."""

    __slots__ = ()

    @property
    def status_code(self) -> int | None:
        """HTTP status code of the response, `201` or any other code (409...). Set by your code, it wins over the
        one of the API.

        Example : 200, 401, 500
        """
        return _whole_or_none(self.get("statusCode"))

    @status_code.setter
    def status_code(self, value: int) -> None:
        self["statusCode"] = value

    @property
    def content_type(self) -> str | None:
        """Content-Type of the response : `text/html`, or any other type ('text/csv'...) for a text output.

        Default : 'application/json'
        """
        return _text_or_none(self.get("contentType"))

    @content_type.setter
    def content_type(self, value: str) -> None:
        self["contentType"] = value

    @property
    def output(self) -> Any:
        """Response data that will be sent to the client. This is the main payload of the API response."""
        return self.get("output")

    @output.setter
    def output(self, value: Any) -> None:
        self["output"] = value

    @property
    def shared(self) -> Obj:
        """An object which travels with this request : what a pre hook puts in it, the API and the post hooks read.
        """
        return cast("Obj", self.get("shared"))

    @shared.setter
    def shared(self, value: Any) -> None:
        self["shared"] = value

    @property
    def errors(self) -> list[ResponseError]:
        """Array of error objects to be returned to the client. Populated when validation or processing errors
        occur.
        """
        return cast("list[ResponseError]", self.get("errors"))

    @errors.setter
    def errors(self, value: Any) -> None:
        self["errors"] = value

    @property
    def warnings(self) -> list[ResponseError]:
        """Array of warning objects to be returned to the client. Populated for non-critical issues that don't
        prevent operation completion.
        """
        return cast("list[ResponseError]", self.get("warnings"))

    @warnings.setter
    def warnings(self, value: Any) -> None:
        self["warnings"] = value

    @property
    def headers(self) -> Obj:
        """Custom HTTP headers to include in the response."""
        return cast("Obj", self.get("headers"))

    @headers.setter
    def headers(self, value: Any) -> None:
        self["headers"] = value


# ───────────────────────────────────────── the calls ─────────────────────────────────────────


class GenFull(Part):
    """`g.sys.db.gen.full` : the calls of `g.sys.db.gen`, each with its whole answer (`ApiResponse`)."""

    __slots__ = ()
    _path = "g.sys.db.gen.full"

    def get_all_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        skip: int | None = None,
        limit: int | None = None,
        sort: Any = None,
        select: Any = None,
        deep: Any = None,
        get_total_count: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[Row]]]:
        """`get_all_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        asked = GetAll(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, skip=skip, limit=limit, sort=sort, select=select, deep=deep,
            get_total_count=get_total_count, other=other,
        )
        return self._link.call("db.gen.getAllGen", [asked, FULL], _full(_values))

    def get_by_id_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        select: Any = None,
        deep: Any = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[Row | None]]:
        """`get_by_id_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        asked = GetById(
            instance, database, collection, id, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, primary_key=primary_key, select=select, deep=deep, other=other,
        )
        return self._link.call("db.gen.getByIdGen", [asked, FULL], _full(_row))

    def save_single_or_multiple_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        save_data: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        skip_concurrency_control: bool | None = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[Saved]]:
        """`save_single_or_multiple_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The
        errors of the API are in it : they are not raised.
        """
        asked = Save(
            instance, database, collection, save_data, table=table, no_cycle=no_cycle,
            skip_hook_running=skip_hook_running, headers=headers, skip_concurrency_control=skip_concurrency_control,
            return_data=return_data, other=other,
        )
        return self._link.call("db.gen.saveSingleOrMultipleGen", [asked, FULL], _full(Saved))

    def master_save_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        save_data: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        skip_concurrency_control: bool | None = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[Saved]]:
        """`master_save_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        asked = Save(
            instance, database, collection, save_data, table=table, no_cycle=no_cycle,
            skip_hook_running=skip_hook_running, headers=headers, skip_concurrency_control=skip_concurrency_control,
            return_data=return_data, other=other,
        )
        return self._link.call("db.gen.masterSaveGen", [asked, FULL], _full(Saved))

    def array_operations_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        select: Any = None,
        operations: Sequence[ArrayOperation | Mapping[str, Any]] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[list[Row]]]]:
        """`array_operations_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of
        the API are in it : they are not raised.
        """
        asked = ArrayOperations(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, select=select, operations=operations, other=other,
        )
        return self._link.call("db.gen.arrayOperationsGen", [asked, FULL], _full(_listed(_values)))

    def update_by_id_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        update_data: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        upsert: bool | None = None,
        return_document: str | None = None,
        select: Any = None,
        deep: Any = None,
        throw_error_if_record_not_found: bool | None = None,
        skip_concurrency_control: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[Row | None]]:
        """`update_by_id_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        asked = UpdateById(
            instance, database, collection, id, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, update_data=update_data, primary_key=primary_key, upsert=upsert,
            return_document=return_document, select=select, deep=deep,
            throw_error_if_record_not_found=throw_error_if_record_not_found,
            skip_concurrency_control=skip_concurrency_control, other=other,
        )
        return self._link.call("db.gen.updateByIdGen", [asked, FULL], _full(_row))

    def update_many_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        update_data: Any = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[UpdateManyResult]]:
        """`update_many_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        asked = UpdateMany(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, update_data=update_data, return_data=return_data, other=other,
        )
        return self._link.call("db.gen.updateManyGen", [asked, FULL], _full(UpdateManyResult.of))

    def replace_by_id_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        update_data: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        upsert: bool | None = None,
        return_document: str | None = None,
        select: Any = None,
        deep: Any = None,
        throw_error_if_record_not_found: bool | None = None,
        skip_concurrency_control: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[Row | None]]:
        """`replace_by_id_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of
        the API are in it : they are not raised.
        """
        asked = UpdateById(
            instance, database, collection, id, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, update_data=update_data, primary_key=primary_key, upsert=upsert,
            return_document=return_document, select=select, deep=deep,
            throw_error_if_record_not_found=throw_error_if_record_not_found,
            skip_concurrency_control=skip_concurrency_control, other=other,
        )
        return self._link.call("db.gen.replaceByIdGen", [asked, FULL], _full(_row))

    def remove_by_id_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        select: Any = None,
        deep: Any = None,
        throw_error_if_record_not_found: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[Row | None]]:
        """`remove_by_id_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        asked = RemoveById(
            instance, database, collection, id, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, primary_key=primary_key, select=select, deep=deep,
            throw_error_if_record_not_found=throw_error_if_record_not_found, other=other,
        )
        return self._link.call("db.gen.removeByIdGen", [asked, FULL], _full(_row))

    def remove_by_query_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[RemoveByQueryResult]]:
        """`remove_by_query_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of
        the API are in it : they are not raised.
        """
        asked = RemoveByQuery(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, return_data=return_data, other=other,
        )
        return self._link.call("db.gen.removeByQueryGen", [asked, FULL], _full(RemoveByQueryResult.of))

    def query_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        sort: Any = None,
        skip: int | None = None,
        limit: int | None = None,
        select: Any = None,
        deep: Any = None,
        group_by: Any = None,
        get_total_count: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[Row]]]:
        """`query_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        asked = Query(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, sort=sort, skip=skip, limit=limit, select=select, deep=deep,
            group_by=group_by, get_total_count=get_total_count, other=other,
        )
        return self._link.call("db.gen.queryGen", [asked, FULL], _full(_values))

    def aggregate_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        aggregate_query: Sequence[Mapping[str, Any]] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[Obj]]]:
        """`aggregate_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        asked = Aggregate(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, aggregate_query=aggregate_query, other=other,
        )
        return self._link.call("db.gen.aggregateGen", [asked, FULL], _full(_values))

    def count_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[int]]:
        """`count_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        asked = Count(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, other=other,
        )
        return self._link.call("db.gen.countGen", [asked, FULL], _full(_whole))

    def distinct_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        distinct_field: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        order: Any = None,
        find: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[Row]]]:
        """`distinct_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        asked = Distinct(
            instance, database, collection, distinct_field, table=table, no_cycle=no_cycle,
            skip_hook_running=skip_hook_running, headers=headers, order=order, find=find, other=other,
        )
        return self._link.call("db.gen.distinctGen", [asked, FULL], _full(_values))

    def distinct_query_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        distinct_field: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        order: Any = None,
        find: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[Row]]]:
        """`distinct_query_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of
        the API are in it : they are not raised.
        """
        asked = Distinct(
            instance, database, collection, distinct_field, table=table, no_cycle=no_cycle,
            skip_hook_running=skip_hook_running, headers=headers, order=order, find=find, other=other,
        )
        return self._link.call("db.gen.distinctQueryGen", [asked, FULL], _full(_values))


class Gen(Part):
    """`g.sys.db.gen` : The same calls on the generated APIs : get_all_gen, query_gen... without schema, `find`
    compares the values as you send them.
    """

    __slots__ = ("_full",)
    _path = "g.sys.db.gen"

    def __init__(self, link: Link) -> None:
        super().__init__(link)
        self._full: GenFull | None = None

    @property
    def full(self) -> GenFull:
        """The same calls, each with its whole answer : `success`, `status_code`, `data`, `errors`…"""
        if self._full is None:
            self._full = GenFull(self._link)
        return self._full

    def get_all_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        skip: int | None = None,
        limit: int | None = None,
        sort: Any = None,
        select: Any = None,
        deep: Any = None,
        get_total_count: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[Row]]:
        """get_all without schema : rows of a table, with find, sort, skip, limit, select, deep, get_total_count.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a `GetAll`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            find: The filter : a value per column, MongoDB operators ($gte, $in, $or...), dotted keys for
                related tables.
            skip: Rows to leave out first.
            limit: At most this many rows.
            sort: "-last_update,first_name" (- for descending), or `{ last_update: -1 }`.
            select: "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
            deep: Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers'
                }]`.
            get_total_count: true : the full response holds `total_count`, the rows `find` matches before skip
                and limit.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = GetAll(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, skip=skip, limit=limit, sort=sort, select=select, deep=deep,
            get_total_count=get_total_count, other=other,
        )
        return self._link.call("db.gen.getAllGen", [asked], _values)

    def get_all_by_stream_gen(
        self,
        query: GetAll | Mapping[str, Any],
        each: Callable[[Row], Any],
    ) -> Awaitable[None]:
        """get_all_by_stream without schema : the rows given one by one to `each`.

        Args:
            query: What is asked : a `GetAll`, or its keys as the API takes them.
            each: The function each row goes to as it arrives : a function, or a coroutine function. What it
                raises ends the call.
        """
        return self._link.stream("db.gen.getAllByStreamGen", query, each)

    def get_by_id_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        select: Any = None,
        deep: Any = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[Row | None]:
        """get_by_id without schema : one row by its primary key, `null` when there is none.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `GetById`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            id: Value of the primary key, or of the column `primary_key`. Required.
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            primary_key: Another column to find the row by.
            select: "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
            deep: Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers'
                }]`.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = GetById(
            instance, database, collection, id, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, primary_key=primary_key, select=select, deep=deep, other=other,
        )
        return self._link.call("db.gen.getByIdGen", [asked], _row)

    def save_single_or_multiple_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        save_data: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        skip_concurrency_control: bool | None = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[Saved]:
        """save_single_or_multiple without schema : inserts `save_data` as it is, one object or an array, and
        answers what the database gives for it : on PostgreSQL the saved rows, a list even for one row. With
        `return_data: false` it returns `{ savedRowsCount }` only.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a `Save`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            save_data: The row to save (an object), or the rows (an array).
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            skip_concurrency_control: Default true, if true, it will allow update by id & replace by id & master
                save without version field and it will not throw error when version is different.
            return_data: Default true : the saved rows are returned. false : only `{ savedRowsCount }`, and the
                rows are not read back.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = Save(
            instance, database, collection, save_data, table=table, no_cycle=no_cycle,
            skip_hook_running=skip_hook_running, headers=headers, skip_concurrency_control=skip_concurrency_control,
            return_data=return_data, other=other,
        )
        return self._link.call("db.gen.saveSingleOrMultipleGen", [asked], Saved)

    def master_save_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        save_data: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        skip_concurrency_control: bool | None = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[Saved]:
        """master_save without schema : the rows are inserted as save_single_or_multiple_gen inserts them, with the
        same answer. With `return_data: false` it returns `{ savedRowsCount }` only.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a `Save`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            save_data: The row to save (an object), or the rows (an array).
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            skip_concurrency_control: Default true, if true, it will allow update by id & replace by id & master
                save without version field and it will not throw error when version is different.
            return_data: Default true : the saved rows are returned. false : only `{ savedRowsCount }`, and the
                rows are not read back.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = Save(
            instance, database, collection, save_data, table=table, no_cycle=no_cycle,
            skip_hook_running=skip_hook_running, headers=headers, skip_concurrency_control=skip_concurrency_control,
            return_data=return_data, other=other,
        )
        return self._link.call("db.gen.masterSaveGen", [asked], Saved)

    def array_operations_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        select: Any = None,
        operations: Sequence[ArrayOperation | Mapping[str, Any]] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[list[Row]]]:
        """array_operations without schema (MongoDB) : one entry per operation, the matched rows with `_id` and the
        changed field.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `ArrayOperations`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            find: The rows to change. Required.
            select: The fields of the rows to answer with. Not sent by g.sys.db.array_operations : its rows hold
                `_id` and the changed field.
            operations: Run one after the other, each on every row `find` matches. Required.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = ArrayOperations(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, select=select, operations=operations, other=other,
        )
        return self._link.call("db.gen.arrayOperationsGen", [asked], _listed(_values))

    def update_by_id_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        update_data: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        upsert: bool | None = None,
        return_document: str | None = None,
        select: Any = None,
        deep: Any = None,
        throw_error_if_record_not_found: bool | None = None,
        skip_concurrency_control: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[Row | None]:
        """update_by_id without schema : the columns of `update_data` of the row with this `id`. Returns the row,
        `null` when there is none.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `UpdateById`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            id: Value of the primary key, or of the column `primary_key`.
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            update_data: The columns to change (update by id), or the whole new row (replace by id).
            primary_key: Another column to find the row by.
            upsert: true : inserts the row when there is none with this id.
            return_document: 'before' : answer with the row as it was before the change. 'after' by default.
            select: "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
            deep: Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers'
                }]`.
            throw_error_if_record_not_found: System will throw when record not found for the operation
            skip_concurrency_control: Default true, if true, it will allow update by id & replace by id & master
                save without version field and it will not throw error when version is different.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = UpdateById(
            instance, database, collection, id, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, update_data=update_data, primary_key=primary_key, upsert=upsert,
            return_document=return_document, select=select, deep=deep,
            throw_error_if_record_not_found=throw_error_if_record_not_found,
            skip_concurrency_control=skip_concurrency_control, other=other,
        )
        return self._link.call("db.gen.updateByIdGen", [asked], _row)

    def update_many_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        update_data: Any = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[UpdateManyResult]:
        """update_many without schema : the columns of `update_data` in every row `find` matches. Returns `{
        updated_rows_count }`, and `updated_rows` with `return_data: true`.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `UpdateMany`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            find: The rows to change. `{}` : every row. Required.
            update_data: The columns to change, with their new values. Required.
            return_data: Default false. true : `updated_rows` is returned too, the rows `find` matched as they
                are after the update.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = UpdateMany(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, update_data=update_data, return_data=return_data, other=other,
        )
        return self._link.call("db.gen.updateManyGen", [asked], UpdateManyResult.of)

    def replace_by_id_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        update_data: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        upsert: bool | None = None,
        return_document: str | None = None,
        select: Any = None,
        deep: Any = None,
        throw_error_if_record_not_found: bool | None = None,
        skip_concurrency_control: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[Row | None]:
        """replace_by_id without schema : the whole row with this `id` becomes `update_data`.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `UpdateById`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            id: Value of the primary key, or of the column `primary_key`.
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            update_data: The columns to change (update by id), or the whole new row (replace by id).
            primary_key: Another column to find the row by.
            upsert: true : inserts the row when there is none with this id.
            return_document: 'before' : answer with the row as it was before the change. 'after' by default.
            select: "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
            deep: Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers'
                }]`.
            throw_error_if_record_not_found: System will throw when record not found for the operation
            skip_concurrency_control: Default true, if true, it will allow update by id & replace by id & master
                save without version field and it will not throw error when version is different.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = UpdateById(
            instance, database, collection, id, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, update_data=update_data, primary_key=primary_key, upsert=upsert,
            return_document=return_document, select=select, deep=deep,
            throw_error_if_record_not_found=throw_error_if_record_not_found,
            skip_concurrency_control=skip_concurrency_control, other=other,
        )
        return self._link.call("db.gen.replaceByIdGen", [asked], _row)

    def remove_by_id_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        select: Any = None,
        deep: Any = None,
        throw_error_if_record_not_found: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[Row | None]:
        """remove_by_id without schema : returns the removed row, `null` when there was none.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `RemoveById`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            id: Value of the primary key, or of the column `primary_key`.
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            primary_key: Another column to find the row by.
            select: "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
            deep: Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers'
                }]`.
            throw_error_if_record_not_found: System will throw when record not found for the operation
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = RemoveById(
            instance, database, collection, id, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, primary_key=primary_key, select=select, deep=deep,
            throw_error_if_record_not_found=throw_error_if_record_not_found, other=other,
        )
        return self._link.call("db.gen.removeByIdGen", [asked], _row)

    def remove_by_query_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[RemoveByQueryResult]:
        """remove_by_query without schema : removes every row `find` matches (without `find`, every row). Returns `{
        deleted_rows_count }`, and `{ deleted_rows, deleted_rows_count, ids }` with `return_data: true`.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `RemoveByQuery`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            find: The rows to remove. Without it, or with `{}`, every row of the table.
            return_data: Default false : only `deleted_rows_count` is returned. true : `deleted_rows` and `ids`
                too, the rows read before they go.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = RemoveByQuery(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, return_data=return_data, other=other,
        )
        return self._link.call("db.gen.removeByQueryGen", [asked], RemoveByQueryResult.of)

    def query_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        sort: Any = None,
        skip: int | None = None,
        limit: int | None = None,
        select: Any = None,
        deep: Any = None,
        group_by: Any = None,
        get_total_count: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[Row]]:
        """query without schema : rows matching `find`, with sort, skip, limit, select, deep, group_by,
        get_total_count.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a `Query`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            find: The filter : a value per column, MongoDB operators ($gte, $in, $or...), dotted keys for
                related tables.
            sort: "-last_update,first_name" (- for descending), or `{ last_update: -1 }`.
            skip: Rows to leave out first.
            limit: At most this many rows.
            select: "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
            deep: Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers'
                }]`.
            group_by: SQL databases : the columns the rows are grouped by.
            get_total_count: true : the full response holds `total_count`, the rows `find` matches before skip
                and limit.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = Query(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, sort=sort, skip=skip, limit=limit, select=select, deep=deep,
            group_by=group_by, get_total_count=get_total_count, other=other,
        )
        return self._link.call("db.gen.queryGen", [asked], _values)

    def query_by_stream_gen(self, query: Query | Mapping[str, Any], each: Callable[[Row], Any]) -> Awaitable[None]:
        """query_by_stream without schema : the rows given one by one to `each`.

        Args:
            query: What is asked : a `Query`, or its keys as the API takes them.
            each: The function each row goes to as it arrives : a function, or a coroutine function. What it
                raises ends the call.
        """
        return self._link.stream("db.gen.queryByStreamGen", query, each)

    def aggregate_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        aggregate_query: Sequence[Mapping[str, Any]] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[Obj]]:
        """aggregate without schema (MongoDB) : the documents of the last stage of `aggregate_query`.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `Aggregate`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            aggregate_query: The pipeline, an array of stages : `[{ $match: { ... } }, { $group: { ... } }]`.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = Aggregate(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, aggregate_query=aggregate_query, other=other,
        )
        return self._link.call("db.gen.aggregateGen", [asked], _values)

    def count_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[int]:
        """count without schema : the rows `find` matches (without `find`, the whole table).

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a `Count`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            find: The rows to count. Without it, the whole table.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = Count(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, other=other,
        )
        return self._link.call("db.gen.countGen", [asked], _whole)

    def distinct_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        distinct_field: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        order: Any = None,
        find: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[Row]]:
        """distinct without schema : the distinct values of a column, or combinations of several, as objects.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `Distinct`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            distinct_field: The column, or the columns of a combination : "first_name,pincode". Required.
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            order: 'asc' (default) or 'desc', one per column : "asc,desc". Also 1 / -1, true / false.
            find: The rows to look at (distinct_query).
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = Distinct(
            instance, database, collection, distinct_field, table=table, no_cycle=no_cycle,
            skip_hook_running=skip_hook_running, headers=headers, order=order, find=find, other=other,
        )
        return self._link.call("db.gen.distinctGen", [asked], _values)

    def distinct_query_gen(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        distinct_field: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        order: Any = None,
        find: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[Row]]:
        """distinct_query without schema : the distinct values among the rows `find` matches.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `Distinct`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            distinct_field: The column, or the columns of a combination : "first_name,pincode". Required.
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            order: 'asc' (default) or 'desc', one per column : "asc,desc". Also 1 / -1, true / false.
            find: The rows to look at (distinct_query).
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = Distinct(
            instance, database, collection, distinct_field, table=table, no_cycle=no_cycle,
            skip_hook_running=skip_hook_running, headers=headers, order=order, find=find, other=other,
        )
        return self._link.call("db.gen.distinctQueryGen", [asked], _values)


class DbFull(Part):
    """`g.sys.db.full` : the calls of `g.sys.db`, each with its whole answer (`ApiResponse`)."""

    __slots__ = ()
    _path = "g.sys.db.full"

    def get_all(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        skip: int | None = None,
        limit: int | None = None,
        sort: Any = None,
        select: Any = None,
        deep: Any = None,
        get_total_count: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[Row]]]:
        """`get_all`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are
        in it : they are not raised.
        """
        asked = GetAll(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, skip=skip, limit=limit, sort=sort, select=select, deep=deep,
            get_total_count=get_total_count, other=other,
        )
        return self._link.call("db.getAll", [asked, FULL], _full(_values))

    def get_by_id(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        select: Any = None,
        deep: Any = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[Row | None]]:
        """`get_by_id`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        asked = GetById(
            instance, database, collection, id, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, primary_key=primary_key, select=select, deep=deep, other=other,
        )
        return self._link.call("db.getById", [asked, FULL], _full(_row))

    def save_single_or_multiple(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        save_data: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        skip_concurrency_control: bool | None = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[Saved]]:
        """`save_single_or_multiple`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors
        of the API are in it : they are not raised.
        """
        asked = Save(
            instance, database, collection, save_data, table=table, no_cycle=no_cycle,
            skip_hook_running=skip_hook_running, headers=headers, skip_concurrency_control=skip_concurrency_control,
            return_data=return_data, other=other,
        )
        return self._link.call("db.saveSingleOrMultiple", [asked, FULL], _full(Saved))

    def master_save(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        save_data: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        skip_concurrency_control: bool | None = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[Saved]]:
        """`master_save`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        asked = Save(
            instance, database, collection, save_data, table=table, no_cycle=no_cycle,
            skip_hook_running=skip_hook_running, headers=headers, skip_concurrency_control=skip_concurrency_control,
            return_data=return_data, other=other,
        )
        return self._link.call("db.masterSave", [asked, FULL], _full(Saved))

    def array_operations(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        select: Any = None,
        operations: Sequence[ArrayOperation | Mapping[str, Any]] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[list[Row]]]]:
        """`array_operations`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        asked = ArrayOperations(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, select=select, operations=operations, other=other,
        )
        return self._link.call("db.arrayOperations", [asked, FULL], _full(_listed(_values)))

    def update_by_id(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        update_data: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        upsert: bool | None = None,
        return_document: str | None = None,
        select: Any = None,
        deep: Any = None,
        throw_error_if_record_not_found: bool | None = None,
        skip_concurrency_control: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[Row | None]]:
        """`update_by_id`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        asked = UpdateById(
            instance, database, collection, id, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, update_data=update_data, primary_key=primary_key, upsert=upsert,
            return_document=return_document, select=select, deep=deep,
            throw_error_if_record_not_found=throw_error_if_record_not_found,
            skip_concurrency_control=skip_concurrency_control, other=other,
        )
        return self._link.call("db.updateById", [asked, FULL], _full(_row))

    def update_many(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        update_data: Any = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[UpdateManyResult]]:
        """`update_many`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        asked = UpdateMany(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, update_data=update_data, return_data=return_data, other=other,
        )
        return self._link.call("db.updateMany", [asked, FULL], _full(UpdateManyResult.of))

    def replace_by_id(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        update_data: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        upsert: bool | None = None,
        return_document: str | None = None,
        select: Any = None,
        deep: Any = None,
        throw_error_if_record_not_found: bool | None = None,
        skip_concurrency_control: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[Row | None]]:
        """`replace_by_id`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        asked = UpdateById(
            instance, database, collection, id, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, update_data=update_data, primary_key=primary_key, upsert=upsert,
            return_document=return_document, select=select, deep=deep,
            throw_error_if_record_not_found=throw_error_if_record_not_found,
            skip_concurrency_control=skip_concurrency_control, other=other,
        )
        return self._link.call("db.replaceById", [asked, FULL], _full(_row))

    def remove_by_id(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        select: Any = None,
        deep: Any = None,
        throw_error_if_record_not_found: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[Row | None]]:
        """`remove_by_id`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        asked = RemoveById(
            instance, database, collection, id, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, primary_key=primary_key, select=select, deep=deep,
            throw_error_if_record_not_found=throw_error_if_record_not_found, other=other,
        )
        return self._link.call("db.removeById", [asked, FULL], _full(_row))

    def remove_by_query(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[RemoveByQueryResult]]:
        """`remove_by_query`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        asked = RemoveByQuery(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, return_data=return_data, other=other,
        )
        return self._link.call("db.removeByQuery", [asked, FULL], _full(RemoveByQueryResult.of))

    def query(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        sort: Any = None,
        skip: int | None = None,
        limit: int | None = None,
        select: Any = None,
        deep: Any = None,
        group_by: Any = None,
        get_total_count: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[Row]]]:
        """`query`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in
        it : they are not raised.
        """
        asked = Query(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, sort=sort, skip=skip, limit=limit, select=select, deep=deep,
            group_by=group_by, get_total_count=get_total_count, other=other,
        )
        return self._link.call("db.query", [asked, FULL], _full(_values))

    def aggregate(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        aggregate_query: Sequence[Mapping[str, Any]] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[Obj]]]:
        """`aggregate`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        asked = Aggregate(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, aggregate_query=aggregate_query, other=other,
        )
        return self._link.call("db.aggregate", [asked, FULL], _full(_values))

    def count(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[int]]:
        """`count`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in
        it : they are not raised.
        """
        asked = Count(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, other=other,
        )
        return self._link.call("db.count", [asked, FULL], _full(_whole))

    def distinct(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        distinct_field: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        order: Any = None,
        find: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[Row]]]:
        """`distinct`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are
        in it : they are not raised.
        """
        asked = Distinct(
            instance, database, collection, distinct_field, table=table, no_cycle=no_cycle,
            skip_hook_running=skip_hook_running, headers=headers, order=order, find=find, other=other,
        )
        return self._link.call("db.distinct", [asked, FULL], _full(_values))

    def distinct_query(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        distinct_field: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        order: Any = None,
        find: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[Row]]]:
        """`distinct_query`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        asked = Distinct(
            instance, database, collection, distinct_field, table=table, no_cycle=no_cycle,
            skip_hook_running=skip_hook_running, headers=headers, order=order, find=find, other=other,
        )
        return self._link.call("db.distinctQuery", [asked, FULL], _full(_values))


class Db(Part):
    """`g.sys.db` : The schema APIs of your tables : get_all, get_by_id, query, save_single_or_multiple,
    master_save, update_by_id, update_many, replace_by_id, remove_by_id, remove_by_query, aggregate, count,
    distinct... `db.gen` : the same without schema.
    """

    __slots__ = ("_gen", "_full",)
    _path = "g.sys.db"

    def __init__(self, link: Link) -> None:
        super().__init__(link)
        self._gen: Gen | None = None
        self._full: DbFull | None = None

    @property
    def gen(self) -> Gen:
        """The same calls on the generated APIs : get_all_gen, query_gen... without schema, `find` compares the
        values as you send them.
        """
        if self._gen is None:
            self._gen = Gen(self._link)
        return self._gen

    @property
    def full(self) -> DbFull:
        """The same calls, each with its whole answer : `success`, `status_code`, `data`, `errors`…"""
        if self._full is None:
            self._full = DbFull(self._link)
        return self._full

    def get_all(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        skip: int | None = None,
        limit: int | None = None,
        sort: Any = None,
        select: Any = None,
        deep: Any = None,
        get_total_count: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[Row]]:
        """Rows of a table : the get all schema API. With find, sort, skip, limit, select, deep, get_total_count.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a `GetAll`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            find: The filter : a value per column, MongoDB operators ($gte, $in, $or...), dotted keys for
                related tables.
            skip: Rows to leave out first.
            limit: At most this many rows.
            sort: "-last_update,first_name" (- for descending), or `{ last_update: -1 }`.
            select: "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
            deep: Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers'
                }]`.
            get_total_count: true : the full response holds `total_count`, the rows `find` matches before skip
                and limit.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = GetAll(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, skip=skip, limit=limit, sort=sort, select=select, deep=deep,
            get_total_count=get_total_count, other=other,
        )
        return self._link.call("db.getAll", [asked], _values)

    def get_all_by_stream(self, query: GetAll | Mapping[str, Any], each: Callable[[Row], Any]) -> Awaitable[None]:
        """Rows of a table one by one, without holding them all in memory : `each` gets each row as it is read. Ends
        when every row was given ; the errors of the API are its errors.

        Args:
            query: What is asked : a `GetAll`, or its keys as the API takes them.
            each: The function each row goes to as it arrives : a function, or a coroutine function. What it
                raises ends the call.
        """
        return self._link.stream("db.getAllByStream", query, each)

    def get_by_id(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        select: Any = None,
        deep: Any = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[Row | None]:
        """One row by its primary key, or by the column named in `primary_key`. `null` when there is none.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `GetById`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            id: Value of the primary key, or of the column `primary_key`. Required.
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            primary_key: Another column to find the row by.
            select: "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
            deep: Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers'
                }]`.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = GetById(
            instance, database, collection, id, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, primary_key=primary_key, select=select, deep=deep, other=other,
        )
        return self._link.call("db.getById", [asked], _row)

    def save_single_or_multiple(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        save_data: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        skip_concurrency_control: bool | None = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[Saved]:
        """Inserts one row (an object in `save_data`) or several (an array). The schema checks, converts and
        completes the values first (ids, defaults, encryption...) ; an error refuses the whole call. Returns the
        saved row, or the saved rows for an array. With `return_data: false` it returns `{ savedRowsCount }`
        only, and does not read the rows back.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a `Save`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            save_data: The row to save (an object), or the rows (an array).
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            skip_concurrency_control: Default true, if true, it will allow update by id & replace by id & master
                save without version field and it will not throw error when version is different.
            return_data: Default true : the saved rows are returned. false : only `{ savedRowsCount }`, and the
                rows are not read back.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = Save(
            instance, database, collection, save_data, table=table, no_cycle=no_cycle,
            skip_hook_running=skip_hook_running, headers=headers, skip_concurrency_control=skip_concurrency_control,
            return_data=return_data, other=other,
        )
        return self._link.call("db.saveSingleOrMultiple", [asked], Saved)

    def master_save(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        save_data: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        skip_concurrency_control: bool | None = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[Saved]:
        """Saves a tree of related rows in one call : each object is inserted, or updated when it has its primary
        key ; nested objects go to their own tables (the relations of the schema) and arrays fill one-to-many
        relations. A failure reverts everything. Returns the saved row, or rows for an array, with the ids of the
        nested rows. With `return_data: false` it returns `{ savedRowsCount }` only.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a `Save`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            save_data: The row to save (an object), or the rows (an array).
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            skip_concurrency_control: Default true, if true, it will allow update by id & replace by id & master
                save without version field and it will not throw error when version is different.
            return_data: Default true : the saved rows are returned. false : only `{ savedRowsCount }`, and the
                rows are not read back.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = Save(
            instance, database, collection, save_data, table=table, no_cycle=no_cycle,
            skip_hook_running=skip_hook_running, headers=headers, skip_concurrency_control=skip_concurrency_control,
            return_data=return_data, other=other,
        )
        return self._link.call("db.masterSave", [asked], Saved)

    def array_operations(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        select: Any = None,
        operations: Sequence[ArrayOperation | Mapping[str, Any]] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[list[Row]]]:
        """MongoDB : changes array fields of every row `find` matches, one operation after the other : push,
        addToSet, pull, pullAll, pop, set. Returns one entry per operation : the rows `find` matches, with `_id`
        and the changed field.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `ArrayOperations`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            find: The rows to change. Required.
            select: The fields of the rows to answer with. Not sent by g.sys.db.array_operations : its rows hold
                `_id` and the changed field.
            operations: Run one after the other, each on every row `find` matches. Required.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = ArrayOperations(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, select=select, operations=operations, other=other,
        )
        return self._link.call("db.arrayOperations", [asked], _listed(_values))

    def update_by_id(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        update_data: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        upsert: bool | None = None,
        return_document: str | None = None,
        select: Any = None,
        deep: Any = None,
        throw_error_if_record_not_found: bool | None = None,
        skip_concurrency_control: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[Row | None]:
        """Updates the row with this `id` : only the columns of `update_data` change. Returns the row after the
        change (`return_document: 'before'` : as it was), `null` when there is no such row
        (`throw_error_if_record_not_found` : a 404).

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `UpdateById`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            id: Value of the primary key, or of the column `primary_key`.
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            update_data: The columns to change (update by id), or the whole new row (replace by id).
            primary_key: Another column to find the row by.
            upsert: true : inserts the row when there is none with this id.
            return_document: 'before' : answer with the row as it was before the change. 'after' by default.
            select: "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
            deep: Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers'
                }]`.
            throw_error_if_record_not_found: System will throw when record not found for the operation
            skip_concurrency_control: Default true, if true, it will allow update by id & replace by id & master
                save without version field and it will not throw error when version is different.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = UpdateById(
            instance, database, collection, id, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, update_data=update_data, primary_key=primary_key, upsert=upsert,
            return_document=return_document, select=select, deep=deep,
            throw_error_if_record_not_found=throw_error_if_record_not_found,
            skip_concurrency_control=skip_concurrency_control, other=other,
        )
        return self._link.call("db.updateById", [asked], _row)

    def update_many(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        update_data: Any = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[UpdateManyResult]:
        """Updates the columns of `update_data` in every row `find` matches. Returns `{ updated_rows_count }`, the
        rows the database really changed. With `return_data: true` it returns `updated_rows` too : the rows
        `find` matched, as they are after the update.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `UpdateMany`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            find: The rows to change. `{}` : every row. Required.
            update_data: The columns to change, with their new values. Required.
            return_data: Default false. true : `updated_rows` is returned too, the rows `find` matched as they
                are after the update.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = UpdateMany(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, update_data=update_data, return_data=return_data, other=other,
        )
        return self._link.call("db.updateMany", [asked], UpdateManyResult.of)

    def replace_by_id(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        update_data: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        upsert: bool | None = None,
        return_document: str | None = None,
        select: Any = None,
        deep: Any = None,
        throw_error_if_record_not_found: bool | None = None,
        skip_concurrency_control: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[Row | None]:
        """Replaces the whole row with this `id` by `update_data`. Returns the new row, `null` when there is no such
        row.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `UpdateById`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            id: Value of the primary key, or of the column `primary_key`.
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            update_data: The columns to change (update by id), or the whole new row (replace by id).
            primary_key: Another column to find the row by.
            upsert: true : inserts the row when there is none with this id.
            return_document: 'before' : answer with the row as it was before the change. 'after' by default.
            select: "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
            deep: Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers'
                }]`.
            throw_error_if_record_not_found: System will throw when record not found for the operation
            skip_concurrency_control: Default true, if true, it will allow update by id & replace by id & master
                save without version field and it will not throw error when version is different.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = UpdateById(
            instance, database, collection, id, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, update_data=update_data, primary_key=primary_key, upsert=upsert,
            return_document=return_document, select=select, deep=deep,
            throw_error_if_record_not_found=throw_error_if_record_not_found,
            skip_concurrency_control=skip_concurrency_control, other=other,
        )
        return self._link.call("db.replaceById", [asked], _row)

    def remove_by_id(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        id: Any = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        primary_key: str | None = None,
        select: Any = None,
        deep: Any = None,
        throw_error_if_record_not_found: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[Row | None]:
        """Removes the row with this `id`. Returns the removed row, `null` when there was none.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `RemoveById`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            id: Value of the primary key, or of the column `primary_key`.
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            primary_key: Another column to find the row by.
            select: "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
            deep: Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers'
                }]`.
            throw_error_if_record_not_found: System will throw when record not found for the operation
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = RemoveById(
            instance, database, collection, id, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, primary_key=primary_key, select=select, deep=deep,
            throw_error_if_record_not_found=throw_error_if_record_not_found, other=other,
        )
        return self._link.call("db.removeById", [asked], _row)

    def remove_by_query(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        return_data: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[RemoveByQueryResult]:
        """Removes every row `find` matches. Without `find`, or with `{}`, every row of the table goes. Returns `{
        deleted_rows_count }`. With `return_data: true` it returns `{ deleted_rows, deleted_rows_count, ids }` :
        the rows are read before they go, as they were.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `RemoveByQuery`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            find: The rows to remove. Without it, or with `{}`, every row of the table.
            return_data: Default false : only `deleted_rows_count` is returned. true : `deleted_rows` and `ids`
                too, the rows read before they go.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = RemoveByQuery(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, return_data=return_data, other=other,
        )
        return self._link.call("db.removeByQuery", [asked], RemoveByQueryResult.of)

    def query(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        sort: Any = None,
        skip: int | None = None,
        limit: int | None = None,
        select: Any = None,
        deep: Any = None,
        group_by: Any = None,
        get_total_count: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[Row]]:
        """Rows matching `find` : the query schema API, with sort, skip, limit, select, deep, group_by (SQL),
        get_total_count. `find` takes the MongoDB operators on every database, and dotted keys reach columns of
        related tables.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a `Query`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            find: The filter : a value per column, MongoDB operators ($gte, $in, $or...), dotted keys for
                related tables.
            sort: "-last_update,first_name" (- for descending), or `{ last_update: -1 }`.
            skip: Rows to leave out first.
            limit: At most this many rows.
            select: "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
            deep: Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers'
                }]`.
            group_by: SQL databases : the columns the rows are grouped by.
            get_total_count: true : the full response holds `total_count`, the rows `find` matches before skip
                and limit.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = Query(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, sort=sort, skip=skip, limit=limit, select=select, deep=deep,
            group_by=group_by, get_total_count=get_total_count, other=other,
        )
        return self._link.call("db.query", [asked], _values)

    def query_by_stream(self, query: Query | Mapping[str, Any], each: Callable[[Row], Any]) -> Awaitable[None]:
        """Like query, the rows given one by one to `each`, without holding them all in memory. Ends when every row
        was given ; the errors of the API are its errors.

        Args:
            query: What is asked : a `Query`, or its keys as the API takes them.
            each: The function each row goes to as it arrives : a function, or a coroutine function. What it
                raises ends the call.
        """
        return self._link.stream("db.queryByStream", query, each)

    def aggregate(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        aggregate_query: Sequence[Mapping[str, Any]] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[Obj]]:
        """MongoDB : runs the aggregation pipeline `aggregate_query` (an array of stages). Returns the documents of
        the last stage.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `Aggregate`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            aggregate_query: The pipeline, an array of stages : `[{ $match: { ... } }, { $group: { ... } }]`.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = Aggregate(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, aggregate_query=aggregate_query, other=other,
        )
        return self._link.call("db.aggregate", [asked], _values)

    def count(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        find: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[int]:
        """Counts the rows `find` matches. Without `find`, or with `{}`, the rows of the whole table.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a `Count`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            find: The rows to count. Without it, the whole table.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = Count(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            headers=headers, find=find, other=other,
        )
        return self._link.call("db.count", [asked], _whole)

    def distinct(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        distinct_field: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        order: Any = None,
        find: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[Row]]:
        """The distinct values of a column, or the distinct combinations of several ("first_name,pincode"), sorted :
        an array of objects, `[{ pincode: 382345 }, { pincode: 382346 }]`. With a filter : distinct_query.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `Distinct`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            distinct_field: The column, or the columns of a combination : "first_name,pincode". Required.
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            order: 'asc' (default) or 'desc', one per column : "asc,desc". Also 1 / -1, true / false.
            find: The rows to look at (distinct_query).
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = Distinct(
            instance, database, collection, distinct_field, table=table, no_cycle=no_cycle,
            skip_hook_running=skip_hook_running, headers=headers, order=order, find=find, other=other,
        )
        return self._link.call("db.distinct", [asked], _values)

    def distinct_query(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        distinct_field: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        headers: Mapping[str, Any] | None = None,
        order: Any = None,
        find: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[Row]]:
        """distinct with a `find` : the distinct values of the column(s) among the rows `find` matches.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `Distinct`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            distinct_field: The column, or the columns of a combination : "first_name,pincode". Required.
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            order: 'asc' (default) or 'desc', one per column : "asc,desc". Also 1 / -1, true / false.
            find: The rows to look at (distinct_query).
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = Distinct(
            instance, database, collection, distinct_field, table=table, no_cycle=no_cycle,
            skip_hook_running=skip_hook_running, headers=headers, order=order, find=find, other=other,
        )
        return self._link.call("db.distinctQuery", [asked], _values)


class SystemFull(Part):
    """`g.sys.system.full` : the calls of `g.sys.system`, each with its whole answer (`ApiResponse`)."""

    __slots__ = ()
    _path = "g.sys.system.full"

    def encrypt(self, data: Any) -> Awaitable[ApiResponse[str]]:
        """`encrypt`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are
        in it : they are not raised.
        """
        return self._link.call("system.encrypt", [data, FULL], _full(_text))

    def encrypt_with(self, data: Any, algorithm: str, pass_: str | None = None) -> Awaitable[ApiResponse[str]]:
        """`encrypt_with`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        return self._link.call("system.encrypt", _args(data, algorithm, pass_) + [FULL], _full(_text))

    def decrypt(self, data: str) -> Awaitable[ApiResponse[Any]]:
        """`decrypt`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are
        in it : they are not raised.
        """
        return self._link.call("system.decrypt", [data, FULL], _full(_anything))

    def decrypt_with(self, data: str, algorithm: str, pass_: str | None = None) -> Awaitable[ApiResponse[Any]]:
        """`decrypt_with`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        return self._link.call("system.decrypt", _args(data, algorithm, pass_) + [FULL], _full(_anything))

    def hash(self, data: Any) -> Awaitable[ApiResponse[str]]:
        """`hash`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in
        it : they are not raised.
        """
        return self._link.call("system.hash", [data, FULL], _full(_text))

    def get_secret(self, name: str, from_secret_name: str | None = None) -> Awaitable[ApiResponse[Any]]:
        """`get_secret`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        return self._link.call("system.getSecret", _args(name, from_secret_name) + [FULL], _full(_anything))

    def get_secrets(
        self,
        names: Sequence[str],
        from_secret_name: str | None = None,
    ) -> Awaitable[ApiResponse[list[Any]]]:
        """`get_secrets`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        return self._link.call("system.getSecret", _args(names, from_secret_name) + [FULL], _full(_values))

    def call_external_api(
        self,
        url: str | Mapping[str, Any] | None = None,
        *,
        method: str | None = None,
        timeout: int | None = None,
        body: Any = None,
        query_params: Mapping[str, Any] | None = None,
        headers: Mapping[str, Any] | None = None,
        id: str | None = None,
        pre_process: Sequence[DataProcess | Mapping[str, Any]] | None = None,
        post_process: Sequence[DataProcess | Mapping[str, Any]] | None = None,
        path_params: Mapping[str, Any] | None = None,
        query_array_format: str | None = None,
        body_type: str | None = None,
        auth: Mapping[str, Any] | None = None,
        response_type: str | None = None,
        download: Any = None,
        follow_redirects: Any = None,
        retry: Any = None,
        throw_on_error: bool | None = None,
        allow_failure: bool | None = None,
        max_response_size: int | None = None,
        only_public_addresses: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[ExternalApiResponse]]:
        """`call_external_api`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of
        the API are in it : they are not raised.
        """
        asked = CallExternalApi(
            url, method=method, timeout=timeout, body=body, query_params=query_params, headers=headers, id=id,
            pre_process=pre_process, post_process=post_process, path_params=path_params,
            query_array_format=query_array_format, body_type=body_type, auth=auth, response_type=response_type,
            download=download, follow_redirects=follow_redirects, retry=retry, throw_on_error=throw_on_error,
            allow_failure=allow_failure, max_response_size=max_response_size,
            only_public_addresses=only_public_addresses, other=other,
        )
        return self._link.call("system.callExternalApi", [asked, FULL], _full(ExternalApiResponse.of))

    def call_external_apis(self, data: Any) -> Awaitable[ApiResponse[list[Any]]]:
        """`call_external_apis`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of
        the API are in it : they are not raised.
        """
        return self._link.call("system.callExternalApi", [data, FULL], _full(_values))

    def get_token(
        self,
        u: str | Mapping[str, Any] | None = None,
        p: str | None = None,
        *,
        name: str | None = None,
        refresh_token: str | None = None,
        expires_in_seconds: int | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[TokenResponse]]:
        """`get_token`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        asked = GetToken(
            u, p, name=name, refresh_token=refresh_token, expires_in_seconds=expires_in_seconds, other=other,
        )
        return self._link.call("system.getToken", [asked, FULL], _full(TokenResponse.of))

    def get_tokens(
        self,
        data: Sequence[GetToken | Mapping[str, Any]],
    ) -> Awaitable[ApiResponse[list[TokenResponse]]]:
        """`get_tokens`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        return self._link.call("system.getToken", [data, FULL], _full(_listed(TokenResponse.of)))

    def execute_query(
        self,
        instance: str | Mapping[str, Any] | None = None,
        query: Any = None,
        *,
        database: str | None = None,
        collection: str | None = None,
        headers: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[Any]]:
        """`execute_query`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        asked = ExecuteQuery(
            instance, query, database=database, collection=collection, headers=headers, other=other,
        )
        return self._link.call("system.executeQuery", [asked, FULL], _full(_anything))

    def get_table_meta(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[TableMetaField]]]:
        """`get_table_meta`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        asked = GetTableMeta(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            other=other,
        )
        return self._link.call("system.getTableMeta", [asked, FULL], _full(_listed(TableMetaField.of)))

    def get_table_metas(
        self,
        data: Sequence[GetTableMeta | Mapping[str, Any]],
    ) -> Awaitable[ApiResponse[list[list[TableMetaField]]]]:
        """`get_table_metas`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        return self._link.call("system.getTableMeta", [data, FULL], _full(_listed(_listed(TableMetaField.of))))

    def create_indexes(
        self,
        keys: Mapping[str, Any] | None = None,
        *,
        indexes: Sequence[IndexDefinition | Mapping[str, Any]] | None = None,
        if_not_exists: bool | None = None,
        continue_on_error: bool | None = None,
        skip_unindexable: bool | None = None,
        source: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[IndexOperationResult]]]:
        """`create_indexes`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        asked = CreateIndexes(
            keys, indexes=indexes, if_not_exists=if_not_exists, continue_on_error=continue_on_error,
            skip_unindexable=skip_unindexable, source=source, other=other,
        )
        return self._link.call("system.createIndexes", [asked, FULL], _full(_listed(IndexOperationResult.of)))

    def drop_indexes(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        indexes: Sequence[str] | None = None,
        if_exists: bool | None = None,
        continue_on_error: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[IndexOperationResult]]]:
        """`drop_indexes`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        asked = DropIndexes(
            instance, database, collection, table=table, indexes=indexes, if_exists=if_exists,
            continue_on_error=continue_on_error, other=other,
        )
        return self._link.call("system.dropIndexes", [asked, FULL], _full(_listed(IndexOperationResult.of)))

    def drop_indexes_of_many(
        self,
        data: Sequence[DropIndexes | Mapping[str, Any]],
    ) -> Awaitable[ApiResponse[list[IndexOperationResult]]]:
        """`drop_indexes_of_many`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of
        the API are in it : they are not raised.
        """
        return self._link.call("system.dropIndexes", [data, FULL], _full(_listed(IndexOperationResult.of)))

    def get_indexes(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[IndexInfo]]]:
        """`get_indexes`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        asked = GetIndexes(
            instance, database, collection, table=table, other=other,
        )
        return self._link.call("system.getIndexes", [asked, FULL], _full(_listed(IndexInfo.of)))

    def get_indexes_of_many(
        self,
        data: Sequence[GetIndexes | Mapping[str, Any]],
    ) -> Awaitable[ApiResponse[list[list[IndexInfo]]]]:
        """`get_indexes_of_many`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of
        the API are in it : they are not raised.
        """
        return self._link.call("system.getIndexes", [data, FULL], _full(_listed(_listed(IndexInfo.of))))

    def apply_recorded_changes(
        self,
        keys: Mapping[str, Any] | None = None,
        *,
        changes: Sequence[Mapping[str, Any]] | None = None,
        dry_run: bool | None = None,
        script: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[RecordedChangeResult]]]:
        """`apply_recorded_changes`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors
        of the API are in it : they are not raised.
        """
        asked = ApplyRecordedChanges(
            keys, changes=changes, dry_run=dry_run, script=script, other=other,
        )
        return self._link.call("system.applyRecordedChanges", [asked, FULL], _full(_listed(RecordedChangeResult.of)))

    def get_lock(
        self,
        name: str | Mapping[str, Any] | None = None,
        *,
        ttl_seconds: float | None = None,
        wait_seconds: float | None = None,
        tries: int | None = None,
        retry_delay_ms: int | None = None,
        max_holders: int | None = None,
        token: str | None = None,
        throw_if_not_acquired: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[Lock]]:
        """`get_lock`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are
        in it : they are not raised.
        """
        asked = GetLock(
            name, ttl_seconds=ttl_seconds, wait_seconds=wait_seconds, tries=tries, retry_delay_ms=retry_delay_ms,
            max_holders=max_holders, token=token, throw_if_not_acquired=throw_if_not_acquired, other=other,
        )
        return self._link.call("system.getLock", [asked, FULL], _full(Lock.of))

    def release_lock(self, token: str) -> Awaitable[ApiResponse[bool]]:
        """`release_lock`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        return self._link.call("system.releaseLock", [token, FULL], _full(_flag))

    def verify_signature(
        self,
        secret: str | Mapping[str, Any] | None = None,
        signature: str | None = None,
        *,
        payload: str | None = None,
        payload_encoding: str | None = None,
        algorithm: str | None = None,
        timestamp: Any = None,
        tolerance_seconds: int | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[bool]]:
        """`verify_signature`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        asked = VerifySignature(
            secret, signature, payload=payload, payload_encoding=payload_encoding, algorithm=algorithm,
            timestamp=timestamp, tolerance_seconds=tolerance_seconds, other=other,
        )
        return self._link.call("system.verifySignature", [asked, FULL], _full(_flag))

    def emit_event(
        self,
        event_name: str,
        event_data: Any = None,
        execute_listeners: Sequence[str] | None = None,
    ) -> Awaitable[ApiResponse[EmittedEvent]]:
        """`emit_event`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        return self._link.call("system.emitEvent", _args(event_name, event_data, execute_listeners) + [FULL], _full(EmittedEvent.of))

    def emit_event_ws(self, event_name: str, event_data: Any = None) -> Awaitable[ApiResponse[int]]:
        """`emit_event_ws`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        return self._link.call("system.emitEventWS", _args(event_name, event_data) + [FULL], _full(_whole))

    def is_valid_data_for_table(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        data: Any = None,
        sending_to: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[ResponseError]]]:
        """`is_valid_data_for_table`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors
        of the API are in it : they are not raised.
        """
        asked = IsValidDataForTable(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            data=data, sending_to=sending_to, other=other,
        )
        return self._link.call("system.isValidDataForTable", [asked, FULL], _full(_listed(ResponseError.of)))

    def is_valid_data_for_tables(
        self,
        data: Sequence[IsValidDataForTable | Mapping[str, Any]],
    ) -> Awaitable[ApiResponse[list[list[ResponseError]]]]:
        """`is_valid_data_for_tables`, with its whole answer : `success`, `status_code`, `data`, `errors`… The
        errors of the API are in it : they are not raised.
        """
        return self._link.call("system.isValidDataForTable", [data, FULL], _full(_listed(_listed(ResponseError.of))))

    def is_valid_data_for_custom_api(
        self,
        name: str | Mapping[str, Any] | None = None,
        *,
        data: Any = None,
        type: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[list[ResponseError]]]:
        """`is_valid_data_for_custom_api`, with its whole answer : `success`, `status_code`, `data`, `errors`… The
        errors of the API are in it : they are not raised.
        """
        asked = IsValidDataForCustomAPI(
            name, data=data, type=type, other=other,
        )
        return self._link.call("system.isValidDataForCustomAPI", [asked, FULL], _full(_listed(ResponseError.of)))

    def is_valid_data_for_custom_apis(
        self,
        data: Sequence[IsValidDataForCustomAPI | Mapping[str, Any]],
    ) -> Awaitable[ApiResponse[list[list[ResponseError]]]]:
        """`is_valid_data_for_custom_apis`, with its whole answer : `success`, `status_code`, `data`, `errors`… The
        errors of the API are in it : they are not raised.
        """
        return self._link.call("system.isValidDataForCustomAPI", [data, FULL], _full(_listed(_listed(ResponseError.of))))

    def is_valid_connection_string(
        self,
        connection_string: str | Mapping[str, Any] | None = None,
        instance_type: str | None = None,
        *,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[Checked]]:
        """`is_valid_connection_string`, with its whole answer : `success`, `status_code`, `data`, `errors`… The
        errors of the API are in it : they are not raised.
        """
        asked = IsValidConnectionString(
            connection_string, instance_type, other=other,
        )
        return self._link.call("system.isValidConnectionString", [asked, FULL], _full(Checked.of))

    def is_valid_connection_strings(
        self,
        data: Sequence[IsValidConnectionString | Mapping[str, Any]],
    ) -> Awaitable[ApiResponse[list[Checked]]]:
        """`is_valid_connection_strings`, with its whole answer : `success`, `status_code`, `data`, `errors`… The
        errors of the API are in it : they are not raised.
        """
        return self._link.call("system.isValidConnectionString", [data, FULL], _full(_listed(Checked.of)))


class System(Part):
    """`g.sys.system` : The system APIs : encrypt, decrypt, hash, get_token, get_secret, call_external_api,
    execute_query, get_table_meta, create_indexes, get_indexes, emit_event, emit_event_ws, data validations...
    """

    __slots__ = ("_full",)
    _path = "g.sys.system"

    def __init__(self, link: Link) -> None:
        super().__init__(link)
        self._full: SystemFull | None = None

    @property
    def full(self) -> SystemFull:
        """The same calls, each with its whole answer : `success`, `status_code`, `data`, `errors`…"""
        if self._full is None:
            self._full = SystemFull(self._link)
        return self._full

    def encrypt(self, data: Any) -> Awaitable[str]:
        """Encrypts any value (serialized first, so decrypt gives the same type back) with
        `common.encryptionAlgorithmFETransfer` and `common.secretFETransfer` of your secret (the keys an app can
        decrypt with), or with the `algorithm` and `pass_` given. Returns the encrypted text.
        """
        return self._link.call("system.encrypt", [data], _text)

    def encrypt_with(self, data: Any, algorithm: str, pass_: str | None = None) -> Awaitable[str]:
        """encrypt with the algorithm and the key given, in place of the ones of your secret : `AES`, `RC4` or
        `TRIPLEDES`.
        """
        return self._link.call("system.encrypt", _args(data, algorithm, pass_), _text)

    def decrypt(self, data: str) -> Awaitable[Any]:
        """Decrypts a text of encrypt, with the same algorithm and key : the value comes back with its type (an
        object for an object). `null` when the text does not decrypt with the key.
        """
        return self._link.call("system.decrypt", [data])

    def decrypt_with(self, data: str, algorithm: str, pass_: str | None = None) -> Awaitable[Any]:
        """decrypt with the algorithm and the key given, in place of the ones of your secret."""
        return self._link.call("system.decrypt", _args(data, algorithm, pass_))

    def hash(self, data: Any) -> Awaitable[str]:
        """Hashes any value (SHA256, with `common.nonce` of your secret, else `common.secret`) : the same value
        always gives the same hex string, the one a field with `conversions: { hashing: true }` stores. Compare
        hashes, not values.
        """
        return self._link.call("system.hash", [data], _text)

    def get_secret(self, name: str, from_secret_name: str | None = None) -> Awaitable[Any]:
        """Reads your secret : `name` is a path with dots ('stripe.apiKey', 'common.connection_string.mysql_8'), a
        path to an object gives the object, and an array of paths gives an array of values. `from_secret_name`
        reads another secret of your account than the default one. A name your default secret has no value for is
        read from the environment : the variables the server lists in `am__secretsFromEnvironment`, and for a
        project moved from Supabase the secrets of its Edge Functions. The page Secrets shows them as read-only
        cards.
        """
        return self._link.call("system.getSecret", _args(name, from_secret_name))

    def get_secrets(self, names: Sequence[str], from_secret_name: str | None = None) -> Awaitable[list[Any]]:
        """get_secret for several paths : their values, in the same order."""
        return self._link.call("system.getSecret", _args(names, from_secret_name), _values)

    def call_external_api(
        self,
        url: str | Mapping[str, Any] | None = None,
        *,
        method: str | None = None,
        timeout: int | None = None,
        body: Any = None,
        query_params: Mapping[str, Any] | None = None,
        headers: Mapping[str, Any] | None = None,
        id: str | None = None,
        pre_process: Sequence[DataProcess | Mapping[str, Any]] | None = None,
        post_process: Sequence[DataProcess | Mapping[str, Any]] | None = None,
        path_params: Mapping[str, Any] | None = None,
        query_array_format: str | None = None,
        body_type: str | None = None,
        auth: Mapping[str, Any] | None = None,
        response_type: str | None = None,
        download: Any = None,
        follow_redirects: Any = None,
        retry: Any = None,
        throw_on_error: bool | None = None,
        allow_failure: bool | None = None,
        max_response_size: int | None = None,
        only_public_addresses: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ExternalApiResponse]:
        """Calls an HTTP API from the server : `{ url, method, headers, query_params, body, timeout }`. Returns its
        answer `{ status_code, ok, headers, body }`, the body parsed when it is JSON. `body_type` sends a form,
        files or bytes, `auth` says who asks, `response_type` and `download` say how the answer is given,
        `follow_redirects`, `retry`, `throw_on_error` and `allow_failure` what happens on the way.

        Args:
            url: Target API endpoint URL. Required. Or every key at once, as the API takes them : a dict, a
                `CallExternalApi`.
            method: HTTP method for the request.
                Default : 'GET'
            timeout: Request timeout in milliseconds.
            body: Request body payload : an object or an array is sent as JSON, a text as it is. `body_type`
                sends it as a form, as a form of several parts with files, as XML or as bytes.
            query_params: URL query parameters.
            headers: HTTP request headers.
            id: Unique identifier for this API call (useful for referencing in pre/post processing).
            pre_process: Data transformations to apply before making the request.
            post_process: Data transformations to apply after receiving the response.
            path_params: Values for the placeholders of the URL : `{ id: 42 }` fills `:id` and `{id}` of
                'https://api.example.com/customers/:id'. Each value is written as a part of a path (`a/b` is
                `a%2Fb`).
            query_array_format: How a list of `query_params` is written : 'json' is `ids=[1,2]`, 'repeat' is
                `ids=1&ids=2`, 'brackets' is `ids[]=1&ids[]=2`, 'comma' is `ids=1,2`.
                Default : 'json'
            body_type: The form the body is sent in : 'json', 'form' (application/x-www-form-urlencoded),
                'multipart' (multipart/form-data : every key of the body is a field, and `{ file: 'reports/a.pdf' }`
                a file of the uploads folder), 'text', 'xml', or 'binary' (bytes, their Base64 text, or `{ file }`).
                Without it an object is sent as JSON, or as the form its `content-type` header names, and a text as
                it is.
            auth: Who asks : `{ type: 'basic', username, password }`, `{ type: 'bearer', token }`, `{ type:
                'apiKey', name, value, in: 'header' | 'query' }`, or `{ type: 'oauth2', tokenUrl, clientId,
                clientSecret, scope }`, whose token is asked for, kept until it ends and renewed when the API
                refuses it.
            response_type: How the body of the answer is given : 'auto' (JSON when it is JSON, else its text,
                and its bytes when it is no text), 'json' (anything else is an error), 'text', 'base64' (its bytes
                as Base64 text) or 'buffer' (its bytes).
                Default : 'auto'
            download: Saves the body of the answer as a file of the uploads folder, and answers with `file` :
                `true` for a place of its own, the place of the file ('reports/a.pdf'), a folder ('reports/'), or `{
                path, fileName }`. Redirects are followed. An answer whose status is not 200 to 299 is no file : it
                is given as any other answer.
            follow_redirects: Follows the redirects of the answer : `true` for 10 at most, or how many. Another
                server is not sent the `authorization` and `cookie` headers.
                Default : false
            retry: Sends the request again when it failed : how many times, or `{ count, delay, factor,
                maxDelay, statusCodes, onNetworkError }`. The statuses 408, 429, 500, 502, 503 and 504 are tried
                again, and a request which got no answer ; a `Retry-After` header of the answer is waited for.
            throw_on_error: Throws when the status of the answer is 400 or above : the error has the status as
                its `code`, and the `status_code`, the `headers` and the `body` of the answer.
                Default : false
            allow_failure: The call may fail : a failure is not thrown, the answer has `ok: false` and the
                `error`, and the calls after it run.
                Default : false
            max_response_size: The most bytes of the answer : 64 MB when it is not given, 2 GB for a `download`.
            only_public_addresses: The address has to be on the internet : for one somebody typed (a webhook, a
                domain). The server looks it up once and refuses it when it leads to the machine itself, to a
                private network or to the metadata of a cloud, and so does each redirect which is followed. The
                error says no more than that.
                Default : false
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = CallExternalApi(
            url, method=method, timeout=timeout, body=body, query_params=query_params, headers=headers, id=id,
            pre_process=pre_process, post_process=post_process, path_params=path_params,
            query_array_format=query_array_format, body_type=body_type, auth=auth, response_type=response_type,
            download=download, follow_redirects=follow_redirects, retry=retry, throw_on_error=throw_on_error,
            allow_failure=allow_failure, max_response_size=max_response_size,
            only_public_addresses=only_public_addresses, other=other,
        )
        return self._link.call("system.callExternalApi", [asked], ExternalApiResponse.of)

    def call_external_apis(self, data: Any) -> Awaitable[list[Any]]:
        """Several calls : a list runs them one after the other, `{ type: 'parallel', data: [...] }` at once, and
        groups nest. `id` names a call, `pre_process` and `post_process` copy values between calls. Gives a list
        of answers, nested like the calls.
        """
        return self._link.call("system.callExternalApi", [data], _values)

    def get_token(
        self,
        u: str | Mapping[str, Any] | None = None,
        p: str | None = None,
        *,
        name: str | None = None,
        refresh_token: str | None = None,
        expires_in_seconds: int | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[TokenResponse]:
        """A token : of an API user (`{ u, p }`, without name), of a person with the `name` of a DB token generator
        (`{ name, u, p }`), or a new one from a `refresh_token`. Returns `{ token, refresh_token, expires_in }`.

        Args:
            u: Username. Or every key at once, as the API takes them : a dict, a `GetToken`.
            p: Password.
            name: Name of token generator
            refresh_token: Refresh token for obtaining a new access token without re-authenticating.
            expires_in_seconds: Token expiration time in seconds. Used to get only AM user token.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = GetToken(
            u, p, name=name, refresh_token=refresh_token, expires_in_seconds=expires_in_seconds, other=other,
        )
        return self._link.call("system.getToken", [asked], TokenResponse.of)

    def get_tokens(self, data: Sequence[GetToken | Mapping[str, Any]]) -> Awaitable[list[TokenResponse]]:
        """Several tokens in one call : the answers in the same order."""
        return self._link.call("system.getToken", [data], _listed(TokenResponse.of))

    def execute_query(
        self,
        instance: str | Mapping[str, Any] | None = None,
        query: Any = None,
        *,
        database: str | None = None,
        collection: str | None = None,
        headers: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[Any]:
        """Runs a query of your own on an instance : SQL text on SQL databases, a command object on MongoDB (`{
        dbStats: 1 }`). Returns what the driver returns, the rows for a SELECT. `database` : required on MongoDB
        and PostgreSQL.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `ExecuteQuery`.
            query: You can give SQL query for SQL based databases.
                PostgreSQL = { text: "SELECT * FROM tasks WHERE owner = $1", values: [owner] } keeps the values
                apart from the SQL.
                MongoDB = You can give object which will be passed in "command" function. ex:
                https://www.mongodb.com/docs/drivers/node/current/usage-examples/command/ Supported commands :
                https://www.mongodb.com/docs/v6.0/reference/command/ Required.
            database: Required on PostgreSQL and MongoDB.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            headers: Headers of the call : x-am-response-case, x-am-cache-control...
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = ExecuteQuery(
            instance, query, database=database, collection=collection, headers=headers, other=other,
        )
        return self._link.call("system.executeQuery", [asked])

    def get_table_meta(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[TableMetaField]]:
        """The columns of a table as the database sees them : name, path, type... On MongoDB, sampled from the
        documents. Handy in a migration which adds a column once.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `GetTableMeta`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = GetTableMeta(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            other=other,
        )
        return self._link.call("system.getTableMeta", [asked], _listed(TableMetaField.of))

    def get_table_metas(
        self,
        data: Sequence[GetTableMeta | Mapping[str, Any]],
    ) -> Awaitable[list[list[TableMetaField]]]:
        """get_table_meta for several tables : one list of columns per table, in the same order."""
        return self._link.call("system.getTableMeta", [data], _listed(_listed(TableMetaField.of)))

    def create_indexes(
        self,
        keys: Mapping[str, Any] | None = None,
        *,
        indexes: Sequence[IndexDefinition | Mapping[str, Any]] | None = None,
        if_not_exists: bool | None = None,
        continue_on_error: bool | None = None,
        skip_unindexable: bool | None = None,
        source: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[IndexOperationResult]]:
        """Creates indexes on your tables and collections, on any of your databases, in one call. With if_not_exists
        (the default) an index that is there already, by name or by the same fields, is reported as EXISTS and
        left alone, so the call can run again and again : a migration script can rely on it.

        Args:
            keys: Every key at once, as the API takes them : a dict, a `CreateIndexes`.
            indexes: The indexes to create. Required.
            if_not_exists: Default true : an index which exists already (same name, or same fields) is reported
                as EXISTS, not created twice.
            continue_on_error: Default true : a failed index does not stop the others, its result says FAILED.
                False : the first failure throws.
            skip_unindexable: Default true : a field the database can not put in a plain index (TEXT, BLOB,
                JSON...) makes the index SKIPPED instead of FAILED.
            source: Who asks, for the index log : "MIGRATION_SCRIPT" from a migration script, "SYSTEM_API" when
                missing.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = CreateIndexes(
            keys, indexes=indexes, if_not_exists=if_not_exists, continue_on_error=continue_on_error,
            skip_unindexable=skip_unindexable, source=source, other=other,
        )
        return self._link.call("system.createIndexes", [asked], _listed(IndexOperationResult.of))

    def drop_indexes(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        indexes: Sequence[str] | None = None,
        if_exists: bool | None = None,
        continue_on_error: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[IndexOperationResult]]:
        """Drops indexes by name. With if_exists (the default) a missing index is reported as NOT_FOUND, not as an
        error.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `DropIndexes`.
            database: Database name. Required.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            indexes: Names of the indexes to drop. Required.
            if_exists: Default true : a missing index is reported as NOT_FOUND.
            continue_on_error: Default true.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = DropIndexes(
            instance, database, collection, table=table, indexes=indexes, if_exists=if_exists,
            continue_on_error=continue_on_error, other=other,
        )
        return self._link.call("system.dropIndexes", [asked], _listed(IndexOperationResult.of))

    def drop_indexes_of_many(
        self,
        data: Sequence[DropIndexes | Mapping[str, Any]],
    ) -> Awaitable[list[IndexOperationResult]]:
        """drop_indexes for several tables in one call."""
        return self._link.call("system.dropIndexes", [data], _listed(IndexOperationResult.of))

    def get_indexes(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[IndexInfo]]:
        """The indexes of a table or collection : name, fields with their order, unique.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `GetIndexes`.
            database: Database name. Required.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = GetIndexes(
            instance, database, collection, table=table, other=other,
        )
        return self._link.call("system.getIndexes", [asked], _listed(IndexInfo.of))

    def get_indexes_of_many(
        self,
        data: Sequence[GetIndexes | Mapping[str, Any]],
    ) -> Awaitable[list[list[IndexInfo]]]:
        """The indexes of several tables : one list per table, in the same order."""
        return self._link.call("system.getIndexes", [data], _listed(_listed(IndexInfo.of)))

    def apply_recorded_changes(
        self,
        keys: Mapping[str, Any] | None = None,
        *,
        changes: Sequence[Mapping[str, Any]] | None = None,
        dry_run: bool | None = None,
        script: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[RecordedChangeResult]]:
        """Makes the changes the panel recorded into a migration script, in order, and is safe to run again and
        again : what a change makes and is there already is left as it is (ALREADY_APPLIED), what it made before
        and is missing (a table removed by hand) is made again (APPLIED), the rest runs once per server. The
        first which fails throws. Any code can call it : a migration script, a custom API, a scheduler, code sent
        from the API Testing page.

        Args:
            keys: Every key at once, as the API takes them : a dict, a `ApplyRecordedChanges`.
            changes: The CHANGES list of the script, in order. Required.
            dry_run: True : nothing runs, each change says whether it would (PENDING).
            script: The name of the script, kept in the log of this server.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = ApplyRecordedChanges(
            keys, changes=changes, dry_run=dry_run, script=script, other=other,
        )
        return self._link.call("system.applyRecordedChanges", [asked], _listed(RecordedChangeResult.of))

    def get_lock(
        self,
        name: str | Mapping[str, Any] | None = None,
        *,
        ttl_seconds: float | None = None,
        wait_seconds: float | None = None,
        tries: int | None = None,
        retry_delay_ms: int | None = None,
        max_holders: int | None = None,
        token: str | None = None,
        throw_if_not_acquired: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[Lock]:
        """Takes a lock shared by every run of your code, on every server and in every runner : one run at a time
        does what it guards (or `max_holders` runs). Give a name, or `{ name, ttl_seconds, wait_seconds, tries,
        retry_delay_ms, max_holders }`. While others hold it the answer is `acquired: false` at once, unless the
        call waits for it. The lock frees itself after ttl_seconds (60 by default) : a run which crashes never
        blocks the others. Code only : no system API answers it over HTTP.

        Args:
            name: The name of the lock : any text of up to 256 characters, of your account only. Runs which ask
                for the same name share the lock, on every server. Required. Or every key at once, as the API takes
                them : a dict, a `GetLock`.
            ttl_seconds: The lock frees itself this many seconds after it was taken (or kept longer), even when
                the code which holds it never releases it : a crash, a timeout, a server which went away. 60 by
                default ; fractions allowed, up to 30 days.
            wait_seconds: How long to wait for the lock while others hold it, in seconds : 0 (the default)
                answers at once. A waiting call gets the lock as soon as it is released.
            tries: How many times to ask for the lock at most. Without wait_seconds : 1 by default ; with it, as
                many as the wait leaves room for.
            retry_delay_ms: The pause between two tries, in milliseconds : 100 by default. A release wakes a
                waiting call at once, whatever the pause.
            max_holders: How many runs may hold the lock at once : 1 by default (one at a time). With 3, three
                runs work at once and the fourth waits : a limit of how many call a service together.
            token: The token of a lock you hold : get_lock keeps that hold for ttl_seconds more, with the same
                token, and takes nothing else. A hold which ended is taken again when the lock is free.
            throw_if_not_acquired: Throw an error when the lock was not taken, instead of answering acquired
                false.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = GetLock(
            name, ttl_seconds=ttl_seconds, wait_seconds=wait_seconds, tries=tries, retry_delay_ms=retry_delay_ms,
            max_holders=max_holders, token=token, throw_if_not_acquired=throw_if_not_acquired, other=other,
        )
        return self._link.call("system.getLock", [asked], Lock.of)

    def release_lock(self, token: str) -> Awaitable[bool]:
        """Releases a lock get_lock gave you : a run which waits for it gets it at once. `true` when your code held
        it until now, `false` when its hold had ended (its ttl_seconds were over : others may have held it
        meanwhile). Give the lock, or its token ; a lock which was not taken releases nothing (`false`). Code
        only, as get_lock.
        """
        return self._link.call("system.releaseLock", [token], _flag)

    def verify_signature(
        self,
        secret: str | Mapping[str, Any] | None = None,
        signature: str | None = None,
        *,
        payload: str | None = None,
        payload_encoding: str | None = None,
        algorithm: str | None = None,
        timestamp: Any = None,
        tolerance_seconds: int | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[bool]:
        """Whether what a caller sent was signed with a secret only you two know : the webhooks of Stripe, GitHub,
        Shopify. The comparison takes as long for a wrong signature as for a right one, so nobody finds the right
        one by its time. `true` or `false`, never an error for a wrong signature. Without `payload` the
        `signature` is compared with the secret itself : a shared key. Code only : no system API answers it over
        HTTP.

        Args:
            secret: The secret you share with the caller. An empty one is an error : it would let everybody in.
                Required. Or every key at once, as the API takes them : a dict, a `VerifySignature`.
            signature: The signature as the caller sent it, in hex or in Base64. What stands before it
                (`sha256=`) is left out. Required.
            payload: What the caller signed : the body as it came, often with a time before it. Without it,
                `signature` is a shared key : compared with the secret itself.
            payload_encoding: 'utf8' (the default), or 'base64' for a payload like `g.req.raw_body`.
            algorithm: The hash of the HMAC : 'sha256' by default.
            timestamp: When the caller signed it (seconds or milliseconds since 1970, or a date), for a
                signature which counts for a while only. Sign it with the payload, else anybody can change it.
            tolerance_seconds: With `timestamp` : how old a signature may be. 300 by default.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = VerifySignature(
            secret, signature, payload=payload, payload_encoding=payload_encoding, algorithm=algorithm,
            timestamp=timestamp, tolerance_seconds=tolerance_seconds, other=other,
        )
        return self._link.call("system.verifySignature", [asked], _flag)

    def emit_event(
        self,
        event_name: str,
        event_data: Any = None,
        execute_listeners: Sequence[str] | None = None,
    ) -> Awaitable[EmittedEvent]:
        """Emits an event of your account : its listeners run with `event_data` (their `g.req.event_data`), every
        one of them or only the ones named in `execute_listeners`. Returns the event with `output_arr`, what each
        listener returned.
        """
        return self._link.call("system.emitEvent", _args(event_name, event_data, execute_listeners), EmittedEvent.of)

    def emit_event_ws(self, event_name: str, event_data: Any = None) -> Awaitable[int]:
        """Sends `event_data` to the clients subscribed to this WebSocket event of your account. Returns how many
        subscriptions it reached.
        """
        return self._link.call("system.emitEventWS", _args(event_name, event_data), _whole)

    def is_valid_data_for_table(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        data: Any = None,
        sending_to: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[ResponseError]]:
        """Runs the schema of a table on `data` without writing anything : the errors a save would give
        (`sending_to: 'UPDATE'` : an update by id, only the fields present are checked). `[]` when the data is
        fine ; an array of data gives one list per object.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `IsValidDataForTable`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            data: One object, or an array of objects : then one error list per object. Required.
            sending_to: 'SAVE' (default) : the required fields must be there. 'UPDATE' : only the fields present
                are checked.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = IsValidDataForTable(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            data=data, sending_to=sending_to, other=other,
        )
        return self._link.call("system.isValidDataForTable", [asked], _listed(ResponseError.of))

    def is_valid_data_for_tables(
        self,
        data: Sequence[IsValidDataForTable | Mapping[str, Any]],
    ) -> Awaitable[list[list[ResponseError]]]:
        """Several checks : one list of errors per item, in the same order."""
        return self._link.call("system.isValidDataForTable", [data], _listed(_listed(ResponseError.of)))

    def is_valid_data_for_custom_api(
        self,
        name: str | Mapping[str, Any] | None = None,
        *,
        data: Any = None,
        type: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[list[ResponseError]]:
        """Checks `data` against the body (`type: 'BODY'`) or query params (`'QUERY_PARAMS'`) schema of a custom
        API, without calling it. `[]` when fine.

        Args:
            name: Name of the custom API. Required. Or every key at once, as the API takes them : a dict, a
                `IsValidDataForCustomAPI`.
            data: The data to check. Required.
            type: 'BODY' : against the schema of the body of the API. 'QUERY_PARAMS' : against the schema of its
                query params. Required.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = IsValidDataForCustomAPI(
            name, data=data, type=type, other=other,
        )
        return self._link.call("system.isValidDataForCustomAPI", [asked], _listed(ResponseError.of))

    def is_valid_data_for_custom_apis(
        self,
        data: Sequence[IsValidDataForCustomAPI | Mapping[str, Any]],
    ) -> Awaitable[list[list[ResponseError]]]:
        """Several checks : one list of errors per item, in the same order."""
        return self._link.call("system.isValidDataForCustomAPI", [data], _listed(_listed(ResponseError.of)))

    def is_valid_connection_string(
        self,
        connection_string: str | Mapping[str, Any] | None = None,
        instance_type: str | None = None,
        *,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[Checked]:
        """Opens a connection with this connection string and closes it : `{ success: true, data: true }` when the
        database answers, else `{ success: false, data: false, error }`. An array gives an array.

        Args:
            connection_string: The connection string to try. Required. Or every key at once, as the API takes
                them : a dict, a `IsValidConnectionString`.
            instance_type: The kind of its database : 'MONGO_DB', 'MYSQL_DB', 'MARIA_DB' or 'POSTGRE_SQL_DB'.
                Required.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = IsValidConnectionString(
            connection_string, instance_type, other=other,
        )
        return self._link.call("system.isValidConnectionString", [asked], Checked.of)

    def is_valid_connection_strings(
        self,
        data: Sequence[IsValidConnectionString | Mapping[str, Any]],
    ) -> Awaitable[list[Checked]]:
        """is_valid_connection_string for several connection strings : one answer per item, in the same order."""
        return self._link.call("system.isValidConnectionString", [data], _listed(Checked.of))


class CacheFull(Part):
    """`g.sys.cache.full` : the calls of `g.sys.cache`, each with its whole answer (`ApiResponse`)."""

    __slots__ = ()
    _path = "g.sys.cache.full"

    def get_key(self, name: str) -> Awaitable[ApiResponse[str | None]]:
        """`get_key`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are
        in it : they are not raised.
        """
        return self._link.call("cache.getKey", [name, FULL], _full(_text_or_none))

    def get_keys(self, names: Sequence[str]) -> Awaitable[ApiResponse[list[Any]]]:
        """`get_keys`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are
        in it : they are not raised.
        """
        return self._link.call("cache.getKey", [names, FULL], _full(_values))

    def set_key(self, name: str, value: str, ttl_seconds: int | None = None) -> Awaitable[ApiResponse[Any]]:
        """`set_key`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are
        in it : they are not raised.
        """
        return self._link.call("cache.setKey", _args(name, value, ttl_seconds) + [FULL], _full(_anything))

    def remove_key(self, name: str) -> Awaitable[ApiResponse[bool]]:
        """`remove_key`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        return self._link.call("cache.removeKey", [name, FULL], _full(_flag))

    def remove_keys(self, names: Sequence[str]) -> Awaitable[ApiResponse[bool]]:
        """`remove_keys`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        return self._link.call("cache.removeKey", [names, FULL], _full(_flag))

    def reset_cache_db(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[ApiResponse[int]]:
        """`reset_cache_db`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        asked = ResetCacheDB(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            other=other,
        )
        return self._link.call("cache.resetCacheDB", [asked, FULL], _full(_whole))

    def reset_cache_dbs(
        self,
        params: Sequence[ResetCacheDB | Mapping[str, Any]],
    ) -> Awaitable[ApiResponse[list[int]]]:
        """`reset_cache_dbs`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        return self._link.call("cache.resetCacheDB", [params, FULL], _full(_listed(_whole)))

    def reset_cache_custom_apis(self, name: str) -> Awaitable[ApiResponse[int]]:
        """`reset_cache_custom_apis`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors
        of the API are in it : they are not raised.
        """
        return self._link.call("cache.resetCacheCustomApis", [name, FULL], _full(_whole))

    def reset_cache_system_apis(self, name: str) -> Awaitable[ApiResponse[int]]:
        """`reset_cache_system_apis`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors
        of the API are in it : they are not raised.
        """
        return self._link.call("cache.resetCacheSystemApis", [name, FULL], _full(_whole))


class Cache(Part):
    """`g.sys.cache` : Your own keys in Redis (get_key, set_key, remove_key) and the resets of the cached answers of
    APIs.
    """

    __slots__ = ("_full",)
    _path = "g.sys.cache"

    def __init__(self, link: Link) -> None:
        super().__init__(link)
        self._full: CacheFull | None = None

    @property
    def full(self) -> CacheFull:
        """The same calls, each with its whole answer : `success`, `status_code`, `data`, `errors`…"""
        if self._full is None:
            self._full = CacheFull(self._link)
        return self._full

    def get_key(self, name: str) -> Awaitable[str | None]:
        """The value of a key, a string (an object you stored is its text of JSON), `null` when it is not there."""
        return self._link.call("cache.getKey", [name], _text_or_none)

    def get_keys(self, names: Sequence[str]) -> Awaitable[list[Any]]:
        """The values of several keys, in the same order : nothing for a key which is not there."""
        return self._link.call("cache.getKey", [names], _values)

    def set_key(self, name: str, value: str, ttl_seconds: int | None = None) -> Awaitable[Any]:
        """Writes a key : the value is a string (an object as its text of JSON), `ttl_seconds` the seconds before it
        expires. Returns the answer of Redis.
        """
        return self._link.call("cache.setKey", _args(name, value, ttl_seconds))

    def set_keys(self, items: Sequence[SetKey | Mapping[str, Any]]) -> Awaitable[Any]:
        """Writes several keys : each with its `key`, its `value`, its `ttl` in seconds, and `nx` (only when the key
        does not exist yet) together with a ttl.
        """
        return self._link.call("cache.setKey", [items])

    def remove_key(self, name: str) -> Awaitable[bool]:
        """Removes keys. No wildcards. Returns true."""
        return self._link.call("cache.removeKey", [name], _flag)

    def remove_keys(self, names: Sequence[str]) -> Awaitable[bool]:
        """Removes several keys. No wildcards. Gives true."""
        return self._link.call("cache.removeKey", [names], _flag)

    def reset_cache_db(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        no_cycle: bool | None = None,
        skip_hook_running: bool | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[int]:
        """Removes the cached answers of the APIs of a table, of a database (no collection) or of an instance (no
        database). Returns how many were removed, -1 for an unknown instance ; an array gives an array.

        Args:
            instance: Instance name. Required. Or every key at once, as the API takes them : a dict, a
                `ResetCacheDB`.
            database: Database name.
            collection: Table or collection name. On PostgreSQL with its schema : "public.orders".
            table: Same as collection.
            no_cycle: If true, it will not throw cycle error.
                true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
                themselves.
                false = Default in Events & pre hooks & post hooks.
                If utility class is called from default true category like custom API, it is true, otherwise false.
            skip_hook_running: Default: true, If true, it will skip pre hook & post hook running.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = ResetCacheDB(
            instance, database, collection, table=table, no_cycle=no_cycle, skip_hook_running=skip_hook_running,
            other=other,
        )
        return self._link.call("cache.resetCacheDB", [asked], _whole)

    def reset_cache_dbs(self, params: Sequence[ResetCacheDB | Mapping[str, Any]]) -> Awaitable[list[int]]:
        """reset_cache_db for several tables : how many answers were removed for each, in the same order."""
        return self._link.call("cache.resetCacheDB", [params], _listed(_whole))

    def reset_cache_custom_apis(self, name: str) -> Awaitable[int]:
        """Removes the cached answers of a custom API, by the name of its settings. Returns how many were removed,
        -1 for an unknown name.
        """
        return self._link.call("cache.resetCacheCustomApis", [name], _whole)

    def reset_cache_system_apis(self, name: str) -> Awaitable[int]:
        """Removes the cached answers of a system API, by its name. Returns how many were removed, -1 for an unknown
        name.
        """
        return self._link.call("cache.resetCacheSystemApis", [name], _whole)


class Tests(Part):
    """`g.sys.test` : Helpers of the test cases. Only available while a test case runs."""

    __slots__ = ()
    _path = "g.sys.test"

    def run_custom_api(
        self,
        name: str | Mapping[str, Any] | None = None,
        *,
        version: str | None = None,
        body: Any = None,
        query: Any = None,
        params: Any = None,
        headers: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[Any]:
        """Runs a custom API of this account here, in the process of the test, with the mocks of the test in effect
        for every `g.sys` call the API makes. Returns what the API returned. The errors it throws are thrown
        here. The pre and post hooks of the API are not run : this is the code of the API alone. With
        `getFullResponse` true : `{ data, status_code, headers, logs, warnings, shared }`.

        Args:
            name: Name of the custom API. Required. Or every key at once, as the API takes them : a dict, a
                `RunCustomApi`.
            version: Version of the API to run (`version` or `name` of the version). Default : the code the API
                serves now.
            body: The body of the request the API is run with.
            query: Its query parameters.
            params: Path parameters of the API.
            headers: Its headers.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = RunCustomApi(
            name, version=version, body=body, query=query, params=params, headers=headers, other=other,
        )
        return self._link.call("test.runCustomApi", [asked])

    def run_custom_api_full(
        self,
        name: str | Mapping[str, Any] | None = None,
        *,
        version: str | None = None,
        body: Any = None,
        query: Any = None,
        params: Any = None,
        headers: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[RunCustomApiResponse]:
        """run_custom_api with the whole answer of the API : its `data`, `status_code`, `headers`, `logs`,
        `warnings` and `shared`.

        Args:
            name: Name of the custom API. Required. Or every key at once, as the API takes them : a dict, a
                `RunCustomApi`.
            version: Version of the API to run (`version` or `name` of the version). Default : the code the API
                serves now.
            body: The body of the request the API is run with.
            query: Its query parameters.
            params: Path parameters of the API.
            headers: Its headers.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = RunCustomApi(
            name, version=version, body=body, query=query, params=params, headers=headers, other=other,
        )
        return self._link.call("test.runCustomApi", [asked, True], RunCustomApiResponse.of)

    def mock(
        self,
        method: str | Mapping[str, Any] | None = None,
        *,
        when: Any = None,
        returns: Any = None,
        error: Any = None,
        times: int | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Awaitable[None]:
        """Adds one or more mocks for the rest of the small test. They win over the mocks of the test case document.
        A mock answers with a value, with errors (`error`), or with a function of the arguments of the call, as
        many times as it says (`times`).

        Args:
            method: The mocked call : the id of the API (`SCHEMA_GET_ALL`) or its name in code
                (`g.sys.db.get_all`, `db.get_all`). Required. Or every key at once, as the API takes them : a dict,
                a `Mock`.
            when: When the mock applies : one entry per argument of the call, in order. An object matches an
                argument which has (at least) the same keys with the same values, at any depth, a string, a number
                or a boolean must be equal, a function is called with the argument and must return true. No `when` :
                the mock answers every call of the method.
            returns: The answer : a value, or a function called with the arguments of the call : what it returns
                is the answer, what it throws the failure of the call.
            error: The call fails with these errors instead, as the API would fail : a text (the message), an
                error `{ message, code }`, a list of errors, or `true`. An error without a `code` has 500.
            times: The mock answers this many calls, then the next mock (or the real API) answers. No `times` :
                every call.
            other: Any other key the API takes, as it is : a key which has no argument here.
        """
        asked = Mock(
            method, when=when, returns=returns, error=error, times=times, other=other,
        )
        return self._link.call("test.mock", [asked], _nothing)

    def mocks(self, mocks: Sequence[Mock | Mapping[str, Any]]) -> Awaitable[None]:
        """Adds several mocks for the rest of the small test."""
        return self._link.call("test.mock", [mocks], _nothing)

    def clear_mocks(self, method: str | None = None) -> Awaitable[None]:
        """Removes the mocks of `method` for the rest of the small test, or every mock when no method is given."""
        return self._link.call("test.clearMocks", _args(method), _nothing)

    def calls(self, method: str | None = None) -> Awaitable[list[MockCall]]:
        """The calls the mocks answered so far in this small test, optionally only those of `method`."""
        return self._link.call("test.calls", _args(method), _listed(MockCall.of))


__all__ = [
    "Aggregate", "ApiResponse", "ApplyRecordedChanges", "ArrayOperation", "ArrayOperations", "Cache", "CacheFull",
    "CallExternalApi", "Checked", "Count", "CreateIndexes", "DataProcess", "Db", "DbFull", "DeepItem", "Distinct",
    "DropIndexes", "EmittedEvent", "ExecuteQuery", "ExternalApiResponse", "Gen", "GenFull", "GetAll", "GetById",
    "GetIndexes", "GetLock", "GetTableMeta", "GetToken", "IndexDefinition", "IndexField", "IndexInfo",
    "IndexOperationResult", "IsValidConnectionString", "IsValidDataForCustomAPI", "IsValidDataForTable", "Lock",
    "Mock", "MockCall", "Query", "RecordedChangeResult", "RemoveById", "RemoveByQuery", "RemoveByQueryResult",
    "Request", "ResetCacheDB", "Response", "ResponseError", "RunCustomApi", "RunCustomApiResponse", "Save",
    "SetKey", "System", "SystemFull", "TableMetaField", "Tests", "TokenResponse", "UpdateById", "UpdateMany",
    "UpdateManyResult", "VerifySignature",
]
