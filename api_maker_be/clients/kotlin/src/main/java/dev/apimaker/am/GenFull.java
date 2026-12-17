// The calls of a part of g.sys, with their types. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;

/** g.sys.db.gen.full : the calls of g.sys.db.gen, each with its whole answer. */
public final class GenFull {
    private final Run run;

    GenFull(Run run) {
        this.run = run;
    }

    /**
     * getAll without schema : rows of a table, with find, sort, skip, limit, select, deep, getTotalCount.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<JsonObject>> getAllGen(GetAll query) {
        return new ApiResponse<>(run.full("db.gen.getAllGen", query), Read::rows);
    }

    /**
     * getById without schema : one row by its primary key, {@code null} when there is none.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<JsonObject> getByIdGen(GetById query) {
        return new ApiResponse<>(run.full("db.gen.getByIdGen", query), Read::row);
    }

    /**
     * saveSingleOrMultiple without schema : inserts {@code saveData} as it is, one object or an array,
     * and answers what the database gives for it : on PostgreSQL the saved rows, a list even for one row.
     * With {@code returnData: false} it returns {@code { savedRowsCount }} only.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Saved> saveSingleOrMultipleGen(Save query) {
        return new ApiResponse<>(run.full("db.gen.saveSingleOrMultipleGen", query), Saved::new);
    }

    /**
     * masterSave without schema : the rows are inserted as saveSingleOrMultipleGen inserts them, with the
     * same answer. With {@code returnData: false} it returns {@code { savedRowsCount }} only.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Saved> masterSaveGen(Save query) {
        return new ApiResponse<>(run.full("db.gen.masterSaveGen", query), Saved::new);
    }

    /**
     * arrayOperations without schema (MongoDB) : one entry per operation, the matched rows with {@code
     * _id} and the changed field.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<List<JsonObject>>> arrayOperationsGen(ArrayOperations query) {
        return new ApiResponse<>(run.full("db.gen.arrayOperationsGen", query), item -> Read.list(item, Read::rows));
    }

    /**
     * updateById without schema : the columns of {@code updateData} of the row with this {@code id}.
     * Returns the row, {@code null} when there is none.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<JsonObject> updateByIdGen(UpdateById query) {
        return new ApiResponse<>(run.full("db.gen.updateByIdGen", query), Read::row);
    }

    /**
     * updateMany without schema : the columns of {@code updateData} in every row {@code find} matches.
     * Returns {@code { updatedRowsCount }}, and {@code updatedRows} with {@code returnData: true}.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<UpdateManyResult> updateManyGen(UpdateMany query) {
        return new ApiResponse<>(run.full("db.gen.updateManyGen", query), UpdateManyResult::of);
    }

    /**
     * replaceById without schema : the whole row with this {@code id} becomes {@code updateData}.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<JsonObject> replaceByIdGen(UpdateById query) {
        return new ApiResponse<>(run.full("db.gen.replaceByIdGen", query), Read::row);
    }

    /**
     * removeById without schema : returns the removed row, {@code null} when there was none.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<JsonObject> removeByIdGen(RemoveById query) {
        return new ApiResponse<>(run.full("db.gen.removeByIdGen", query), Read::row);
    }

    /**
     * removeByQuery without schema : removes every row {@code find} matches (without {@code find}, every
     * row). Returns {@code { deletedRowsCount }}, and {@code { deletedRows, deletedRowsCount, ids }} with
     * {@code returnData: true}.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<RemoveByQueryResult> removeByQueryGen(RemoveByQuery query) {
        return new ApiResponse<>(run.full("db.gen.removeByQueryGen", query), RemoveByQueryResult::of);
    }

    /**
     * query without schema : rows matching {@code find}, with sort, skip, limit, select, deep, groupBy,
     * getTotalCount.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<JsonObject>> queryGen(Query query) {
        return new ApiResponse<>(run.full("db.gen.queryGen", query), Read::rows);
    }

    /**
     * aggregate without schema (MongoDB) : the documents of the last stage of {@code aggregateQuery}.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<JsonObject>> aggregateGen(Aggregate query) {
        return new ApiResponse<>(run.full("db.gen.aggregateGen", query), Read::rows);
    }

    /**
     * count without schema : the rows {@code find} matches (without {@code find}, the whole table).
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Long> countGen(Count query) {
        return new ApiResponse<>(run.full("db.gen.countGen", query), Read::whole);
    }

    /**
     * distinct without schema : the distinct values of a column, or combinations of several, as objects.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<JsonObject>> distinctGen(Distinct query) {
        return new ApiResponse<>(run.full("db.gen.distinctGen", query), Read::rows);
    }

    /**
     * distinctQuery without schema : the distinct values among the rows {@code find} matches.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<JsonObject>> distinctQueryGen(Distinct query) {
        return new ApiResponse<>(run.full("db.gen.distinctQueryGen", query), Read::rows);
    }
}
