// The calls of a part of g.sys, with their types. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;

/** g.sys.db.full : the calls of g.sys.db, each with its whole answer. */
public final class DbFull {
    private final Run run;

    DbFull(Run run) {
        this.run = run;
    }

    /**
     * Rows of a table : the get all schema API. With find, sort, skip, limit, select, deep,
     * getTotalCount.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<JsonObject>> getAll(GetAll query) {
        return new ApiResponse<>(run.full("db.getAll", query), Read::rows);
    }

    /**
     * One row by its primary key, or by the column named in {@code primaryKey}. {@code null} when there
     * is none.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<JsonObject> getById(GetById query) {
        return new ApiResponse<>(run.full("db.getById", query), Read::row);
    }

    /**
     * Inserts one row (an object in {@code saveData}) or several (an array). The schema checks, converts
     * and completes the values first (ids, defaults, encryption...) ; an error refuses the whole call.
     * Returns the saved row, or the saved rows for an array. With {@code returnData: false} it returns
     * {@code { savedRowsCount }} only, and does not read the rows back.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Saved> saveSingleOrMultiple(Save query) {
        return new ApiResponse<>(run.full("db.saveSingleOrMultiple", query), Saved::new);
    }

    /**
     * Saves a tree of related rows in one call : each object is inserted, or updated when it has its
     * primary key ; nested objects go to their own tables (the relations of the schema) and arrays fill
     * one-to-many relations. A failure reverts everything. Returns the saved row, or rows for an array,
     * with the ids of the nested rows. With {@code returnData: false} it returns {@code { savedRowsCount
     * }} only.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Saved> masterSave(Save query) {
        return new ApiResponse<>(run.full("db.masterSave", query), Saved::new);
    }

    /**
     * MongoDB : changes array fields of every row {@code find} matches, one operation after the other :
     * push, addToSet, pull, pullAll, pop, set. Returns one entry per operation : the rows {@code find}
     * matches, with {@code _id} and the changed field.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<List<JsonObject>>> arrayOperations(ArrayOperations query) {
        return new ApiResponse<>(run.full("db.arrayOperations", query), item -> Read.list(item, Read::rows));
    }

    /**
     * Updates the row with this {@code id} : only the columns of {@code updateData} change. Returns the
     * row after the change ({@code returnDocument: 'before'} : as it was), {@code null} when there is no
     * such row ({@code throwErrorIfRecordNotFound} : a 404).
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<JsonObject> updateById(UpdateById query) {
        return new ApiResponse<>(run.full("db.updateById", query), Read::row);
    }

    /**
     * Updates the columns of {@code updateData} in every row {@code find} matches. Returns {@code {
     * updatedRowsCount }}, the rows the database really changed. With {@code returnData: true} it returns
     * {@code updatedRows} too : the rows {@code find} matched, as they are after the update.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<UpdateManyResult> updateMany(UpdateMany query) {
        return new ApiResponse<>(run.full("db.updateMany", query), UpdateManyResult::of);
    }

    /**
     * Replaces the whole row with this {@code id} by {@code updateData}. Returns the new row, {@code
     * null} when there is no such row.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<JsonObject> replaceById(UpdateById query) {
        return new ApiResponse<>(run.full("db.replaceById", query), Read::row);
    }

    /**
     * Removes the row with this {@code id}. Returns the removed row, {@code null} when there was none.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<JsonObject> removeById(RemoveById query) {
        return new ApiResponse<>(run.full("db.removeById", query), Read::row);
    }

    /**
     * Removes every row {@code find} matches. Without {@code find}, or with {@code {}}, every row of the
     * table goes. Returns {@code { deletedRowsCount }}. With {@code returnData: true} it returns {@code {
     * deletedRows, deletedRowsCount, ids }} : the rows are read before they go, as they were.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<RemoveByQueryResult> removeByQuery(RemoveByQuery query) {
        return new ApiResponse<>(run.full("db.removeByQuery", query), RemoveByQueryResult::of);
    }

    /**
     * Rows matching {@code find} : the query schema API, with sort, skip, limit, select, deep, groupBy
     * (SQL), getTotalCount. {@code find} takes the MongoDB operators on every database, and dotted keys
     * reach columns of related tables.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<JsonObject>> query(Query query) {
        return new ApiResponse<>(run.full("db.query", query), Read::rows);
    }

    /**
     * MongoDB : runs the aggregation pipeline {@code aggregateQuery} (an array of stages). Returns the
     * documents of the last stage.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<JsonObject>> aggregate(Aggregate query) {
        return new ApiResponse<>(run.full("db.aggregate", query), Read::rows);
    }

    /**
     * Counts the rows {@code find} matches. Without {@code find}, or with {@code {}}, the rows of the
     * whole table.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Long> count(Count query) {
        return new ApiResponse<>(run.full("db.count", query), Read::whole);
    }

    /**
     * The distinct values of a column, or the distinct combinations of several ("first_name,pincode"),
     * sorted : an array of objects, {@code [{ pincode: 382345 }, { pincode: 382346 }]}. With a filter :
     * distinctQuery.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<JsonObject>> distinct(Distinct query) {
        return new ApiResponse<>(run.full("db.distinct", query), Read::rows);
    }

    /**
     * distinct with a {@code find} : the distinct values of the column(s) among the rows {@code find}
     * matches.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<JsonObject>> distinctQuery(Distinct query) {
        return new ApiResponse<>(run.full("db.distinctQuery", query), Read::rows);
    }
}
