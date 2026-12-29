"""The types of `g` in a function (`def main(g: G)`), where a call gives its answer at once : the calls of `g.sys` as
the module `typed` has them, not awaited. Written from types.ts : do not edit.
"""

from typing import Any, Callable, Mapping, Sequence

from . import Errors as _Errors
from . import Logger
from .base import Obj, Row, Saved
from .typed import (
    Aggregate, ApiResponse, ApplyRecordedChanges, ArrayOperation, ArrayOperations, CallExternalApi, Checked, Count,
    CreateIndexes, DataProcess, DeepItem, Distinct, DropIndexes, EmittedEvent, ExecuteQuery, ExternalApiResponse,
    GetAll, GetById, GetIndexes, GetLock, GetTableMeta, GetToken, IndexDefinition, IndexField, IndexInfo,
    IndexOperationResult, IsValidConnectionString, IsValidDataForCustomAPI, IsValidDataForTable, Lock, Mock,
    MockCall, Query, RecordedChangeResult, RemoveById, RemoveByQuery, RemoveByQueryResult, Request, ResetCacheDB,
    Response, ResponseError, RunCustomApi, RunCustomApiResponse, Save, SetKey, TableMetaField, TokenResponse,
    UpdateById, UpdateMany, UpdateManyResult, VerifySignature,
)


class GenFull:
    """`g.sys.db.gen.full` : the calls of `g.sys.db.gen`, each with its whole answer (`ApiResponse`)."""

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
    ) -> ApiResponse[list[Row]]:
        """`get_all_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[Row | None]:
        """`get_by_id_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[Saved]:
        """`save_single_or_multiple_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The
        errors of the API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[Saved]:
        """`master_save_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[list[list[Row]]]:
        """`array_operations_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of
        the API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[Row | None]:
        """`update_by_id_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[UpdateManyResult]:
        """`update_many_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[Row | None]:
        """`replace_by_id_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of
        the API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[Row | None]:
        """`remove_by_id_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[RemoveByQueryResult]:
        """`remove_by_query_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of
        the API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[list[Row]]:
        """`query_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[list[Obj]]:
        """`aggregate_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[int]:
        """`count_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[list[Row]]:
        """`distinct_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[list[Row]]:
        """`distinct_query_gen`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of
        the API are in it : they are not raised.
        """
        ...


class Gen:
    """`g.sys.db.gen` : The same calls on the generated APIs : get_all_gen, query_gen... without schema, `find`
    compares the values as you send them.
    """

    @property
    def full(self) -> GenFull:
        """The same calls, each with its whole answer : `success`, `status_code`, `data`, `errors`…"""
        ...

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
    ) -> list[Row]:
        """get_all without schema : rows of a table, with find, sort, skip, limit, select, deep, get_total_count."""
        ...

    def get_all_by_stream_gen(self, query: GetAll | Mapping[str, Any], each: Callable[[Row], Any]) -> None:
        """get_all_by_stream without schema : the rows given one by one to `each`."""
        ...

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
    ) -> Row | None:
        """get_by_id without schema : one row by its primary key, `null` when there is none."""
        ...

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
    ) -> Saved:
        """save_single_or_multiple without schema : inserts `save_data` as it is, one object or an array, and
        answers what the database gives for it : on PostgreSQL the saved rows, a list even for one row. With
        `return_data: false` it returns `{ savedRowsCount }` only.
        """
        ...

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
    ) -> Saved:
        """master_save without schema : the rows are inserted as save_single_or_multiple_gen inserts them, with the
        same answer. With `return_data: false` it returns `{ savedRowsCount }` only.
        """
        ...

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
    ) -> list[list[Row]]:
        """array_operations without schema (MongoDB) : one entry per operation, the matched rows with `_id` and the
        changed field.
        """
        ...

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
    ) -> Row | None:
        """update_by_id without schema : the columns of `update_data` of the row with this `id`. Returns the row,
        `null` when there is none.
        """
        ...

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
    ) -> UpdateManyResult:
        """update_many without schema : the columns of `update_data` in every row `find` matches. Returns `{
        updated_rows_count }`, and `updated_rows` with `return_data: true`.
        """
        ...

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
    ) -> Row | None:
        """replace_by_id without schema : the whole row with this `id` becomes `update_data`."""
        ...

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
    ) -> Row | None:
        """remove_by_id without schema : returns the removed row, `null` when there was none."""
        ...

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
    ) -> RemoveByQueryResult:
        """remove_by_query without schema : removes every row `find` matches (without `find`, every row). Returns `{
        deleted_rows_count }`, and `{ deleted_rows, deleted_rows_count, ids }` with `return_data: true`.
        """
        ...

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
    ) -> list[Row]:
        """query without schema : rows matching `find`, with sort, skip, limit, select, deep, group_by,
        get_total_count.
        """
        ...

    def query_by_stream_gen(self, query: Query | Mapping[str, Any], each: Callable[[Row], Any]) -> None:
        """query_by_stream without schema : the rows given one by one to `each`."""
        ...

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
    ) -> list[Obj]:
        """aggregate without schema (MongoDB) : the documents of the last stage of `aggregate_query`."""
        ...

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
    ) -> int:
        """count without schema : the rows `find` matches (without `find`, the whole table)."""
        ...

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
    ) -> list[Row]:
        """distinct without schema : the distinct values of a column, or combinations of several, as objects."""
        ...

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
    ) -> list[Row]:
        """distinct_query without schema : the distinct values among the rows `find` matches."""
        ...


class DbFull:
    """`g.sys.db.full` : the calls of `g.sys.db`, each with its whole answer (`ApiResponse`)."""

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
    ) -> ApiResponse[list[Row]]:
        """`get_all`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are
        in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[Row | None]:
        """`get_by_id`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[Saved]:
        """`save_single_or_multiple`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors
        of the API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[Saved]:
        """`master_save`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[list[list[Row]]]:
        """`array_operations`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[Row | None]:
        """`update_by_id`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[UpdateManyResult]:
        """`update_many`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[Row | None]:
        """`replace_by_id`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[Row | None]:
        """`remove_by_id`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[RemoveByQueryResult]:
        """`remove_by_query`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[list[Row]]:
        """`query`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in
        it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[list[Obj]]:
        """`aggregate`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[int]:
        """`count`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in
        it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[list[Row]]:
        """`distinct`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are
        in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[list[Row]]:
        """`distinct_query`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        ...


class Db:
    """`g.sys.db` : The schema APIs of your tables : get_all, get_by_id, query, save_single_or_multiple,
    master_save, update_by_id, update_many, replace_by_id, remove_by_id, remove_by_query, aggregate, count,
    distinct... `db.gen` : the same without schema.
    """

    @property
    def gen(self) -> Gen:
        """The same calls on the generated APIs : get_all_gen, query_gen... without schema, `find` compares the
        values as you send them.
        """
        ...

    @property
    def full(self) -> DbFull:
        """The same calls, each with its whole answer : `success`, `status_code`, `data`, `errors`…"""
        ...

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
    ) -> list[Row]:
        """Rows of a table : the get all schema API. With find, sort, skip, limit, select, deep, get_total_count."""
        ...

    def get_all_by_stream(self, query: GetAll | Mapping[str, Any], each: Callable[[Row], Any]) -> None:
        """Rows of a table one by one, without holding them all in memory : `each` gets each row as it is read. Ends
        when every row was given ; the errors of the API are its errors.
        """
        ...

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
    ) -> Row | None:
        """One row by its primary key, or by the column named in `primary_key`. `null` when there is none."""
        ...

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
    ) -> Saved:
        """Inserts one row (an object in `save_data`) or several (an array). The schema checks, converts and
        completes the values first (ids, defaults, encryption...) ; an error refuses the whole call. Returns the
        saved row, or the saved rows for an array. With `return_data: false` it returns `{ savedRowsCount }`
        only, and does not read the rows back.
        """
        ...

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
    ) -> Saved:
        """Saves a tree of related rows in one call : each object is inserted, or updated when it has its primary
        key ; nested objects go to their own tables (the relations of the schema) and arrays fill one-to-many
        relations. A failure reverts everything. Returns the saved row, or rows for an array, with the ids of the
        nested rows. With `return_data: false` it returns `{ savedRowsCount }` only.
        """
        ...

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
    ) -> list[list[Row]]:
        """MongoDB : changes array fields of every row `find` matches, one operation after the other : push,
        addToSet, pull, pullAll, pop, set. Returns one entry per operation : the rows `find` matches, with `_id`
        and the changed field.
        """
        ...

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
    ) -> Row | None:
        """Updates the row with this `id` : only the columns of `update_data` change. Returns the row after the
        change (`return_document: 'before'` : as it was), `null` when there is no such row
        (`throw_error_if_record_not_found` : a 404).
        """
        ...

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
    ) -> UpdateManyResult:
        """Updates the columns of `update_data` in every row `find` matches. Returns `{ updated_rows_count }`, the
        rows the database really changed. With `return_data: true` it returns `updated_rows` too : the rows
        `find` matched, as they are after the update.
        """
        ...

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
    ) -> Row | None:
        """Replaces the whole row with this `id` by `update_data`. Returns the new row, `null` when there is no such
        row.
        """
        ...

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
    ) -> Row | None:
        """Removes the row with this `id`. Returns the removed row, `null` when there was none."""
        ...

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
    ) -> RemoveByQueryResult:
        """Removes every row `find` matches. Without `find`, or with `{}`, every row of the table goes. Returns `{
        deleted_rows_count }`. With `return_data: true` it returns `{ deleted_rows, deleted_rows_count, ids }` :
        the rows are read before they go, as they were.
        """
        ...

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
    ) -> list[Row]:
        """Rows matching `find` : the query schema API, with sort, skip, limit, select, deep, group_by (SQL),
        get_total_count. `find` takes the MongoDB operators on every database, and dotted keys reach columns of
        related tables.
        """
        ...

    def query_by_stream(self, query: Query | Mapping[str, Any], each: Callable[[Row], Any]) -> None:
        """Like query, the rows given one by one to `each`, without holding them all in memory. Ends when every row
        was given ; the errors of the API are its errors.
        """
        ...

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
    ) -> list[Obj]:
        """MongoDB : runs the aggregation pipeline `aggregate_query` (an array of stages). Returns the documents of
        the last stage.
        """
        ...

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
    ) -> int:
        """Counts the rows `find` matches. Without `find`, or with `{}`, the rows of the whole table."""
        ...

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
    ) -> list[Row]:
        """The distinct values of a column, or the distinct combinations of several ("first_name,pincode"), sorted :
        an array of objects, `[{ pincode: 382345 }, { pincode: 382346 }]`. With a filter : distinct_query.
        """
        ...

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
    ) -> list[Row]:
        """distinct with a `find` : the distinct values of the column(s) among the rows `find` matches."""
        ...


class SystemFull:
    """`g.sys.system.full` : the calls of `g.sys.system`, each with its whole answer (`ApiResponse`)."""

    def encrypt(self, data: Any) -> ApiResponse[str]:
        """`encrypt`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are
        in it : they are not raised.
        """
        ...

    def encrypt_with(self, data: Any, algorithm: str, pass_: str | None = None) -> ApiResponse[str]:
        """`encrypt_with`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

    def decrypt(self, data: str) -> ApiResponse[Any]:
        """`decrypt`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are
        in it : they are not raised.
        """
        ...

    def decrypt_with(self, data: str, algorithm: str, pass_: str | None = None) -> ApiResponse[Any]:
        """`decrypt_with`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

    def hash(self, data: Any) -> ApiResponse[str]:
        """`hash`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in
        it : they are not raised.
        """
        ...

    def get_secret(self, name: str, from_secret_name: str | None = None) -> ApiResponse[Any]:
        """`get_secret`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

    def get_secrets(self, names: Sequence[str], from_secret_name: str | None = None) -> ApiResponse[list[Any]]:
        """`get_secrets`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[ExternalApiResponse]:
        """`call_external_api`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of
        the API are in it : they are not raised.
        """
        ...

    def call_external_apis(self, data: Any) -> ApiResponse[list[Any]]:
        """`call_external_apis`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of
        the API are in it : they are not raised.
        """
        ...

    def get_token(
        self,
        u: str | Mapping[str, Any] | None = None,
        p: str | None = None,
        *,
        name: str | None = None,
        refresh_token: str | None = None,
        expires_in_seconds: int | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> ApiResponse[TokenResponse]:
        """`get_token`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

    def get_tokens(self, data: Sequence[GetToken | Mapping[str, Any]]) -> ApiResponse[list[TokenResponse]]:
        """`get_tokens`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

    def execute_query(
        self,
        instance: str | Mapping[str, Any] | None = None,
        query: Any = None,
        *,
        database: str | None = None,
        collection: str | None = None,
        headers: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> ApiResponse[Any]:
        """`execute_query`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[list[TableMetaField]]:
        """`get_table_meta`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        ...

    def get_table_metas(
        self,
        data: Sequence[GetTableMeta | Mapping[str, Any]],
    ) -> ApiResponse[list[list[TableMetaField]]]:
        """`get_table_metas`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[list[IndexOperationResult]]:
        """`create_indexes`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[list[IndexOperationResult]]:
        """`drop_indexes`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

    def drop_indexes_of_many(
        self,
        data: Sequence[DropIndexes | Mapping[str, Any]],
    ) -> ApiResponse[list[IndexOperationResult]]:
        """`drop_indexes_of_many`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of
        the API are in it : they are not raised.
        """
        ...

    def get_indexes(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> ApiResponse[list[IndexInfo]]:
        """`get_indexes`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

    def get_indexes_of_many(
        self,
        data: Sequence[GetIndexes | Mapping[str, Any]],
    ) -> ApiResponse[list[list[IndexInfo]]]:
        """`get_indexes_of_many`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of
        the API are in it : they are not raised.
        """
        ...

    def apply_recorded_changes(
        self,
        keys: Mapping[str, Any] | None = None,
        *,
        changes: Sequence[Mapping[str, Any]] | None = None,
        dry_run: bool | None = None,
        script: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> ApiResponse[list[RecordedChangeResult]]:
        """`apply_recorded_changes`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors
        of the API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[Lock]:
        """`get_lock`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are
        in it : they are not raised.
        """
        ...

    def release_lock(self, token: str) -> ApiResponse[bool]:
        """`release_lock`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[bool]:
        """`verify_signature`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        ...

    def emit_event(
        self,
        event_name: str,
        event_data: Any = None,
        execute_listeners: Sequence[str] | None = None,
    ) -> ApiResponse[EmittedEvent]:
        """`emit_event`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

    def emit_event_ws(self, event_name: str, event_data: Any = None) -> ApiResponse[int]:
        """`emit_event_ws`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[list[ResponseError]]:
        """`is_valid_data_for_table`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors
        of the API are in it : they are not raised.
        """
        ...

    def is_valid_data_for_tables(
        self,
        data: Sequence[IsValidDataForTable | Mapping[str, Any]],
    ) -> ApiResponse[list[list[ResponseError]]]:
        """`is_valid_data_for_tables`, with its whole answer : `success`, `status_code`, `data`, `errors`… The
        errors of the API are in it : they are not raised.
        """
        ...

    def is_valid_data_for_custom_api(
        self,
        name: str | Mapping[str, Any] | None = None,
        *,
        data: Any = None,
        type: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> ApiResponse[list[ResponseError]]:
        """`is_valid_data_for_custom_api`, with its whole answer : `success`, `status_code`, `data`, `errors`… The
        errors of the API are in it : they are not raised.
        """
        ...

    def is_valid_data_for_custom_apis(
        self,
        data: Sequence[IsValidDataForCustomAPI | Mapping[str, Any]],
    ) -> ApiResponse[list[list[ResponseError]]]:
        """`is_valid_data_for_custom_apis`, with its whole answer : `success`, `status_code`, `data`, `errors`… The
        errors of the API are in it : they are not raised.
        """
        ...

    def is_valid_connection_string(
        self,
        connection_string: str | Mapping[str, Any] | None = None,
        instance_type: str | None = None,
        *,
        other: Mapping[str, Any] | None = None,
    ) -> ApiResponse[Checked]:
        """`is_valid_connection_string`, with its whole answer : `success`, `status_code`, `data`, `errors`… The
        errors of the API are in it : they are not raised.
        """
        ...

    def is_valid_connection_strings(
        self,
        data: Sequence[IsValidConnectionString | Mapping[str, Any]],
    ) -> ApiResponse[list[Checked]]:
        """`is_valid_connection_strings`, with its whole answer : `success`, `status_code`, `data`, `errors`… The
        errors of the API are in it : they are not raised.
        """
        ...


class System:
    """`g.sys.system` : The system APIs : encrypt, decrypt, hash, get_token, get_secret, call_external_api,
    execute_query, get_table_meta, create_indexes, get_indexes, emit_event, emit_event_ws, data validations...
    """

    @property
    def full(self) -> SystemFull:
        """The same calls, each with its whole answer : `success`, `status_code`, `data`, `errors`…"""
        ...

    def encrypt(self, data: Any) -> str:
        """Encrypts any value (serialized first, so decrypt gives the same type back) with
        `common.encryptionAlgorithmFETransfer` and `common.secretFETransfer` of your secret (the keys an app can
        decrypt with), or with the `algorithm` and `pass_` given. Returns the encrypted text.
        """
        ...

    def encrypt_with(self, data: Any, algorithm: str, pass_: str | None = None) -> str:
        """encrypt with the algorithm and the key given, in place of the ones of your secret : `AES`, `RC4` or
        `TRIPLEDES`.
        """
        ...

    def decrypt(self, data: str) -> Any:
        """Decrypts a text of encrypt, with the same algorithm and key : the value comes back with its type (an
        object for an object). `null` when the text does not decrypt with the key.
        """
        ...

    def decrypt_with(self, data: str, algorithm: str, pass_: str | None = None) -> Any:
        """decrypt with the algorithm and the key given, in place of the ones of your secret."""
        ...

    def hash(self, data: Any) -> str:
        """Hashes any value (SHA256, with `common.nonce` of your secret, else `common.secret`) : the same value
        always gives the same hex string, the one a field with `conversions: { hashing: true }` stores. Compare
        hashes, not values.
        """
        ...

    def get_secret(self, name: str, from_secret_name: str | None = None) -> Any:
        """Reads your secret : `name` is a path with dots ('stripe.apiKey', 'common.connection_string.mysql_8'), a
        path to an object gives the object, and an array of paths gives an array of values. `from_secret_name`
        reads another secret of your account than the default one. A name your default secret has no value for is
        read from the environment : the variables the server lists in `am__secretsFromEnvironment`, and for a
        project moved from Supabase the secrets of its Edge Functions. The page Secrets shows them as read-only
        cards.
        """
        ...

    def get_secrets(self, names: Sequence[str], from_secret_name: str | None = None) -> list[Any]:
        """get_secret for several paths : their values, in the same order."""
        ...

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
    ) -> ExternalApiResponse:
        """Calls an HTTP API from the server : `{ url, method, headers, query_params, body, timeout }`. Returns its
        answer `{ status_code, ok, headers, body }`, the body parsed when it is JSON. `body_type` sends a form,
        files or bytes, `auth` says who asks, `response_type` and `download` say how the answer is given,
        `follow_redirects`, `retry`, `throw_on_error` and `allow_failure` what happens on the way.
        """
        ...

    def call_external_apis(self, data: Any) -> list[Any]:
        """Several calls : a list runs them one after the other, `{ type: 'parallel', data: [...] }` at once, and
        groups nest. `id` names a call, `pre_process` and `post_process` copy values between calls. Gives a list
        of answers, nested like the calls.
        """
        ...

    def get_token(
        self,
        u: str | Mapping[str, Any] | None = None,
        p: str | None = None,
        *,
        name: str | None = None,
        refresh_token: str | None = None,
        expires_in_seconds: int | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> TokenResponse:
        """A token : of an API user (`{ u, p }`, without name), of a person with the `name` of a DB token generator
        (`{ name, u, p }`), or a new one from a `refresh_token`. Returns `{ token, refresh_token, expires_in }`.
        """
        ...

    def get_tokens(self, data: Sequence[GetToken | Mapping[str, Any]]) -> list[TokenResponse]:
        """Several tokens in one call : the answers in the same order."""
        ...

    def execute_query(
        self,
        instance: str | Mapping[str, Any] | None = None,
        query: Any = None,
        *,
        database: str | None = None,
        collection: str | None = None,
        headers: Mapping[str, Any] | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> Any:
        """Runs a query of your own on an instance : SQL text on SQL databases, a command object on MongoDB (`{
        dbStats: 1 }`). Returns what the driver returns, the rows for a SELECT. `database` : required on MongoDB
        and PostgreSQL.
        """
        ...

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
    ) -> list[TableMetaField]:
        """The columns of a table as the database sees them : name, path, type... On MongoDB, sampled from the
        documents. Handy in a migration which adds a column once.
        """
        ...

    def get_table_metas(self, data: Sequence[GetTableMeta | Mapping[str, Any]]) -> list[list[TableMetaField]]:
        """get_table_meta for several tables : one list of columns per table, in the same order."""
        ...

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
    ) -> list[IndexOperationResult]:
        """Creates indexes on your tables and collections, on any of your databases, in one call. With if_not_exists
        (the default) an index that is there already, by name or by the same fields, is reported as EXISTS and
        left alone, so the call can run again and again : a migration script can rely on it.
        """
        ...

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
    ) -> list[IndexOperationResult]:
        """Drops indexes by name. With if_exists (the default) a missing index is reported as NOT_FOUND, not as an
        error.
        """
        ...

    def drop_indexes_of_many(self, data: Sequence[DropIndexes | Mapping[str, Any]]) -> list[IndexOperationResult]:
        """drop_indexes for several tables in one call."""
        ...

    def get_indexes(
        self,
        instance: str | Mapping[str, Any] | None = None,
        database: str | None = None,
        collection: str | None = None,
        *,
        table: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> list[IndexInfo]:
        """The indexes of a table or collection : name, fields with their order, unique."""
        ...

    def get_indexes_of_many(self, data: Sequence[GetIndexes | Mapping[str, Any]]) -> list[list[IndexInfo]]:
        """The indexes of several tables : one list per table, in the same order."""
        ...

    def apply_recorded_changes(
        self,
        keys: Mapping[str, Any] | None = None,
        *,
        changes: Sequence[Mapping[str, Any]] | None = None,
        dry_run: bool | None = None,
        script: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> list[RecordedChangeResult]:
        """Makes the changes the panel recorded into a migration script, in order, and is safe to run again and
        again : what a change makes and is there already is left as it is (ALREADY_APPLIED), what it made before
        and is missing (a table removed by hand) is made again (APPLIED), the rest runs once per server. The
        first which fails throws. Any code can call it : a migration script, a custom API, a scheduler, code sent
        from the API Testing page.
        """
        ...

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
    ) -> Lock:
        """Takes a lock shared by every run of your code, on every server and in every runner : one run at a time
        does what it guards (or `max_holders` runs). Give a name, or `{ name, ttl_seconds, wait_seconds, tries,
        retry_delay_ms, max_holders }`. While others hold it the answer is `acquired: false` at once, unless the
        call waits for it. The lock frees itself after ttl_seconds (60 by default) : a run which crashes never
        blocks the others. Code only : no system API answers it over HTTP.
        """
        ...

    def release_lock(self, token: str) -> bool:
        """Releases a lock get_lock gave you : a run which waits for it gets it at once. `true` when your code held
        it until now, `false` when its hold had ended (its ttl_seconds were over : others may have held it
        meanwhile). Give the lock, or its token ; a lock which was not taken releases nothing (`false`). Code
        only, as get_lock.
        """
        ...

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
    ) -> bool:
        """Whether what a caller sent was signed with a secret only you two know : the webhooks of Stripe, GitHub,
        Shopify. The comparison takes as long for a wrong signature as for a right one, so nobody finds the right
        one by its time. `true` or `false`, never an error for a wrong signature. Without `payload` the
        `signature` is compared with the secret itself : a shared key. Code only : no system API answers it over
        HTTP.
        """
        ...

    def emit_event(
        self,
        event_name: str,
        event_data: Any = None,
        execute_listeners: Sequence[str] | None = None,
    ) -> EmittedEvent:
        """Emits an event of your account : its listeners run with `event_data` (their `g.req.event_data`), every
        one of them or only the ones named in `execute_listeners`. Returns the event with `output_arr`, what each
        listener returned.
        """
        ...

    def emit_event_ws(self, event_name: str, event_data: Any = None) -> int:
        """Sends `event_data` to the clients subscribed to this WebSocket event of your account. Returns how many
        subscriptions it reached.
        """
        ...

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
    ) -> list[ResponseError]:
        """Runs the schema of a table on `data` without writing anything : the errors a save would give
        (`sending_to: 'UPDATE'` : an update by id, only the fields present are checked). `[]` when the data is
        fine ; an array of data gives one list per object.
        """
        ...

    def is_valid_data_for_tables(
        self,
        data: Sequence[IsValidDataForTable | Mapping[str, Any]],
    ) -> list[list[ResponseError]]:
        """Several checks : one list of errors per item, in the same order."""
        ...

    def is_valid_data_for_custom_api(
        self,
        name: str | Mapping[str, Any] | None = None,
        *,
        data: Any = None,
        type: str | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> list[ResponseError]:
        """Checks `data` against the body (`type: 'BODY'`) or query params (`'QUERY_PARAMS'`) schema of a custom
        API, without calling it. `[]` when fine.
        """
        ...

    def is_valid_data_for_custom_apis(
        self,
        data: Sequence[IsValidDataForCustomAPI | Mapping[str, Any]],
    ) -> list[list[ResponseError]]:
        """Several checks : one list of errors per item, in the same order."""
        ...

    def is_valid_connection_string(
        self,
        connection_string: str | Mapping[str, Any] | None = None,
        instance_type: str | None = None,
        *,
        other: Mapping[str, Any] | None = None,
    ) -> Checked:
        """Opens a connection with this connection string and closes it : `{ success: true, data: true }` when the
        database answers, else `{ success: false, data: false, error }`. An array gives an array.
        """
        ...

    def is_valid_connection_strings(
        self,
        data: Sequence[IsValidConnectionString | Mapping[str, Any]],
    ) -> list[Checked]:
        """is_valid_connection_string for several connection strings : one answer per item, in the same order."""
        ...


class CacheFull:
    """`g.sys.cache.full` : the calls of `g.sys.cache`, each with its whole answer (`ApiResponse`)."""

    def get_key(self, name: str) -> ApiResponse[str | None]:
        """`get_key`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are
        in it : they are not raised.
        """
        ...

    def get_keys(self, names: Sequence[str]) -> ApiResponse[list[Any]]:
        """`get_keys`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are
        in it : they are not raised.
        """
        ...

    def set_key(self, name: str, value: str, ttl_seconds: int | None = None) -> ApiResponse[Any]:
        """`set_key`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are
        in it : they are not raised.
        """
        ...

    def remove_key(self, name: str) -> ApiResponse[bool]:
        """`remove_key`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

    def remove_keys(self, names: Sequence[str]) -> ApiResponse[bool]:
        """`remove_keys`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API
        are in it : they are not raised.
        """
        ...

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
    ) -> ApiResponse[int]:
        """`reset_cache_db`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        ...

    def reset_cache_dbs(self, params: Sequence[ResetCacheDB | Mapping[str, Any]]) -> ApiResponse[list[int]]:
        """`reset_cache_dbs`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors of the
        API are in it : they are not raised.
        """
        ...

    def reset_cache_custom_apis(self, name: str) -> ApiResponse[int]:
        """`reset_cache_custom_apis`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors
        of the API are in it : they are not raised.
        """
        ...

    def reset_cache_system_apis(self, name: str) -> ApiResponse[int]:
        """`reset_cache_system_apis`, with its whole answer : `success`, `status_code`, `data`, `errors`… The errors
        of the API are in it : they are not raised.
        """
        ...


class Cache:
    """`g.sys.cache` : Your own keys in Redis (get_key, set_key, remove_key) and the resets of the cached answers of
    APIs.
    """

    @property
    def full(self) -> CacheFull:
        """The same calls, each with its whole answer : `success`, `status_code`, `data`, `errors`…"""
        ...

    def get_key(self, name: str) -> str | None:
        """The value of a key, a string (an object you stored is its text of JSON), `null` when it is not there."""
        ...

    def get_keys(self, names: Sequence[str]) -> list[Any]:
        """The values of several keys, in the same order : nothing for a key which is not there."""
        ...

    def set_key(self, name: str, value: str, ttl_seconds: int | None = None) -> Any:
        """Writes a key : the value is a string (an object as its text of JSON), `ttl_seconds` the seconds before it
        expires. Returns the answer of Redis.
        """
        ...

    def set_keys(self, items: Sequence[SetKey | Mapping[str, Any]]) -> Any:
        """Writes several keys : each with its `key`, its `value`, its `ttl` in seconds, and `nx` (only when the key
        does not exist yet) together with a ttl.
        """
        ...

    def remove_key(self, name: str) -> bool:
        """Removes keys. No wildcards. Returns true."""
        ...

    def remove_keys(self, names: Sequence[str]) -> bool:
        """Removes several keys. No wildcards. Gives true."""
        ...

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
    ) -> int:
        """Removes the cached answers of the APIs of a table, of a database (no collection) or of an instance (no
        database). Returns how many were removed, -1 for an unknown instance ; an array gives an array.
        """
        ...

    def reset_cache_dbs(self, params: Sequence[ResetCacheDB | Mapping[str, Any]]) -> list[int]:
        """reset_cache_db for several tables : how many answers were removed for each, in the same order."""
        ...

    def reset_cache_custom_apis(self, name: str) -> int:
        """Removes the cached answers of a custom API, by the name of its settings. Returns how many were removed,
        -1 for an unknown name.
        """
        ...

    def reset_cache_system_apis(self, name: str) -> int:
        """Removes the cached answers of a system API, by its name. Returns how many were removed, -1 for an unknown
        name.
        """
        ...


class Tests:
    """`g.sys.test` : Helpers of the test cases. Only available while a test case runs."""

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
    ) -> Any:
        """Runs a custom API of this account here, in the process of the test, with the mocks of the test in effect
        for every `g.sys` call the API makes. Returns what the API returned. The errors it throws are thrown
        here. The pre and post hooks of the API are not run : this is the code of the API alone. With
        `getFullResponse` true : `{ data, status_code, headers, logs, warnings, shared }`.
        """
        ...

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
    ) -> RunCustomApiResponse:
        """run_custom_api with the whole answer of the API : its `data`, `status_code`, `headers`, `logs`,
        `warnings` and `shared`.
        """
        ...

    def mock(
        self,
        method: str | Mapping[str, Any] | None = None,
        *,
        when: Any = None,
        returns: Any = None,
        error: Any = None,
        times: int | None = None,
        other: Mapping[str, Any] | None = None,
    ) -> None:
        """Adds one or more mocks for the rest of the small test. They win over the mocks of the test case document.
        A mock answers with a value, with errors (`error`), or with a function of the arguments of the call, as
        many times as it says (`times`).
        """
        ...

    def mocks(self, mocks: Sequence[Mock | Mapping[str, Any]]) -> None:
        """Adds several mocks for the rest of the small test."""
        ...

    def clear_mocks(self, method: str | None = None) -> None:
        """Removes the mocks of `method` for the rest of the small test, or every mock when no method is given."""
        ...

    def calls(self, method: str | None = None) -> list[MockCall]:
        """The calls the mocks answered so far in this small test, optionally only those of `method`."""
        ...


class Sys:
    """`g.sys` in a function : the calls of the server, each with its types. A call gives its answer at once."""

    @property
    def db(self) -> Db: ...
    @property
    def system(self) -> System: ...
    @property
    def cache(self) -> Cache: ...
    @property
    def test(self) -> Tests: ...
    def call(self, api: str, *args: Any) -> Any: ...


class G:
    """What a function of the code gets (`def main(g: G)`) : `g.req`, `g.res`, `g.sys`, `g.logger`, `g.shared`."""

    Errors = _Errors
    req: Request
    res: Response
    sys: Sys
    logger: Logger
    shared: Obj
