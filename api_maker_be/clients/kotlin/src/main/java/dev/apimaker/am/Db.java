// The calls of a part of g.sys, with their types. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;

/**
 * g.sys.db : The schema APIs of your tables : getAll, getById, query, saveSingleOrMultiple, masterSave,
 * updateById, updateMany, replaceById, removeById, removeByQuery, aggregate, count, distinct... {@code
 * db.gen} : the same without schema.
 */
public final class Db {
    private final Run run;

    /**
     * The same calls on the generated APIs : getAllGen, queryGen... without schema, {@code find} compares
     * the values as you send them.
     */
    public final Gen gen;

    /**
     * The same calls, each with its whole answer : {@code success}, {@code statusCode}, {@code data},
     * {@code errors}, {@code totalCount}… The errors of the API are in the answer, they are not thrown.
     */
    public final DbFull full;

    Db(Run run) {
        this.run = run;
        this.gen = new Gen(run);
        this.full = new DbFull(run);
    }

    /**
     * Rows of a table : the get all schema API. With find, sort, skip, limit, select, deep,
     * getTotalCount.
     */
    public List<JsonObject> getAll(GetAll query) {
        return Read.rows(run.call("db.getAll", query));
    }

    /**
     * Rows of a table one by one, without holding them all in memory : {@code each} gets each row as it
     * is read. Ends when every row was given ; the errors of the API are its errors.
     */
    public void getAllByStream(GetAll query, Rows each) {
        run.stream("db.getAllByStream", query, each);
    }

    /**
     * One row by its primary key, or by the column named in {@code primaryKey}. {@code null} when there
     * is none.
     */
    public JsonObject getById(GetById query) {
        return Read.row(run.call("db.getById", query));
    }

    /**
     * Inserts one row (an object in {@code saveData}) or several (an array). The schema checks, converts
     * and completes the values first (ids, defaults, encryption...) ; an error refuses the whole call.
     * Returns the saved row, or the saved rows for an array. With {@code returnData: false} it returns
     * {@code { savedRowsCount }} only, and does not read the rows back.
     */
    public Saved saveSingleOrMultiple(Save query) {
        return new Saved(run.call("db.saveSingleOrMultiple", query));
    }

    /**
     * Saves a tree of related rows in one call : each object is inserted, or updated when it has its
     * primary key ; nested objects go to their own tables (the relations of the schema) and arrays fill
     * one-to-many relations. A failure reverts everything. Returns the saved row, or rows for an array,
     * with the ids of the nested rows. With {@code returnData: false} it returns {@code { savedRowsCount
     * }} only.
     */
    public Saved masterSave(Save query) {
        return new Saved(run.call("db.masterSave", query));
    }

    /**
     * MongoDB : changes array fields of every row {@code find} matches, one operation after the other :
     * push, addToSet, pull, pullAll, pop, set. Returns one entry per operation : the rows {@code find}
     * matches, with {@code _id} and the changed field.
     */
    public List<List<JsonObject>> arrayOperations(ArrayOperations query) {
        return Read.list(run.call("db.arrayOperations", query), Read::rows);
    }

    /**
     * Updates the row with this {@code id} : only the columns of {@code updateData} change. Returns the
     * row after the change ({@code returnDocument: 'before'} : as it was), {@code null} when there is no
     * such row ({@code throwErrorIfRecordNotFound} : a 404).
     */
    public JsonObject updateById(UpdateById query) {
        return Read.row(run.call("db.updateById", query));
    }

    /**
     * Updates the columns of {@code updateData} in every row {@code find} matches. Returns {@code {
     * updatedRowsCount }}, the rows the database really changed. With {@code returnData: true} it returns
     * {@code updatedRows} too : the rows {@code find} matched, as they are after the update.
     */
    public UpdateManyResult updateMany(UpdateMany query) {
        return UpdateManyResult.of(run.call("db.updateMany", query));
    }

    /**
     * Replaces the whole row with this {@code id} by {@code updateData}. Returns the new row, {@code
     * null} when there is no such row.
     */
    public JsonObject replaceById(UpdateById query) {
        return Read.row(run.call("db.replaceById", query));
    }

    /** Removes the row with this {@code id}. Returns the removed row, {@code null} when there was none. */
    public JsonObject removeById(RemoveById query) {
        return Read.row(run.call("db.removeById", query));
    }

    /**
     * Removes every row {@code find} matches. Without {@code find}, or with {@code {}}, every row of the
     * table goes. Returns {@code { deletedRowsCount }}. With {@code returnData: true} it returns {@code {
     * deletedRows, deletedRowsCount, ids }} : the rows are read before they go, as they were.
     */
    public RemoveByQueryResult removeByQuery(RemoveByQuery query) {
        return RemoveByQueryResult.of(run.call("db.removeByQuery", query));
    }

    /**
     * Rows matching {@code find} : the query schema API, with sort, skip, limit, select, deep, groupBy
     * (SQL), getTotalCount. {@code find} takes the MongoDB operators on every database, and dotted keys
     * reach columns of related tables.
     */
    public List<JsonObject> query(Query query) {
        return Read.rows(run.call("db.query", query));
    }

    /**
     * Like query, the rows given one by one to {@code each}, without holding them all in memory. Ends
     * when every row was given ; the errors of the API are its errors.
     */
    public void queryByStream(Query query, Rows each) {
        run.stream("db.queryByStream", query, each);
    }

    /**
     * MongoDB : runs the aggregation pipeline {@code aggregateQuery} (an array of stages). Returns the
     * documents of the last stage.
     */
    public List<JsonObject> aggregate(Aggregate query) {
        return Read.rows(run.call("db.aggregate", query));
    }

    /**
     * Counts the rows {@code find} matches. Without {@code find}, or with {@code {}}, the rows of the
     * whole table.
     */
    public long count(Count query) {
        return Read.whole(run.call("db.count", query));
    }

    /**
     * The distinct values of a column, or the distinct combinations of several ("first_name,pincode"),
     * sorted : an array of objects, {@code [{ pincode: 382345 }, { pincode: 382346 }]}. With a filter :
     * distinctQuery.
     */
    public List<JsonObject> distinct(Distinct query) {
        return Read.rows(run.call("db.distinct", query));
    }

    /**
     * distinct with a {@code find} : the distinct values of the column(s) among the rows {@code find}
     * matches.
     */
    public List<JsonObject> distinctQuery(Distinct query) {
        return Read.rows(run.call("db.distinctQuery", query));
    }
}
