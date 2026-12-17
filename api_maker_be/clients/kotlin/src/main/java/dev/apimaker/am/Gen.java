// The calls of a part of g.sys, with their types. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;

/**
 * g.sys.db.gen : The same calls on the generated APIs : getAllGen, queryGen... without schema, {@code
 * find} compares the values as you send them.
 */
public final class Gen {
    private final Run run;

    /**
     * The same calls, each with its whole answer : {@code success}, {@code statusCode}, {@code data},
     * {@code errors}, {@code totalCount}… The errors of the API are in the answer, they are not thrown.
     */
    public final GenFull full;

    Gen(Run run) {
        this.run = run;
        this.full = new GenFull(run);
    }

    /** getAll without schema : rows of a table, with find, sort, skip, limit, select, deep, getTotalCount. */
    public List<JsonObject> getAllGen(GetAll query) {
        return Read.rows(run.call("db.gen.getAllGen", query));
    }

    /** getAllByStream without schema : the rows given one by one to {@code each}. */
    public void getAllByStreamGen(GetAll query, Rows each) {
        run.stream("db.gen.getAllByStreamGen", query, each);
    }

    /** getById without schema : one row by its primary key, {@code null} when there is none. */
    public JsonObject getByIdGen(GetById query) {
        return Read.row(run.call("db.gen.getByIdGen", query));
    }

    /**
     * saveSingleOrMultiple without schema : inserts {@code saveData} as it is, one object or an array,
     * and answers what the database gives for it : on PostgreSQL the saved rows, a list even for one row.
     * With {@code returnData: false} it returns {@code { savedRowsCount }} only.
     */
    public Saved saveSingleOrMultipleGen(Save query) {
        return new Saved(run.call("db.gen.saveSingleOrMultipleGen", query));
    }

    /**
     * masterSave without schema : the rows are inserted as saveSingleOrMultipleGen inserts them, with the
     * same answer. With {@code returnData: false} it returns {@code { savedRowsCount }} only.
     */
    public Saved masterSaveGen(Save query) {
        return new Saved(run.call("db.gen.masterSaveGen", query));
    }

    /**
     * arrayOperations without schema (MongoDB) : one entry per operation, the matched rows with {@code
     * _id} and the changed field.
     */
    public List<List<JsonObject>> arrayOperationsGen(ArrayOperations query) {
        return Read.list(run.call("db.gen.arrayOperationsGen", query), Read::rows);
    }

    /**
     * updateById without schema : the columns of {@code updateData} of the row with this {@code id}.
     * Returns the row, {@code null} when there is none.
     */
    public JsonObject updateByIdGen(UpdateById query) {
        return Read.row(run.call("db.gen.updateByIdGen", query));
    }

    /**
     * updateMany without schema : the columns of {@code updateData} in every row {@code find} matches.
     * Returns {@code { updatedRowsCount }}, and {@code updatedRows} with {@code returnData: true}.
     */
    public UpdateManyResult updateManyGen(UpdateMany query) {
        return UpdateManyResult.of(run.call("db.gen.updateManyGen", query));
    }

    /** replaceById without schema : the whole row with this {@code id} becomes {@code updateData}. */
    public JsonObject replaceByIdGen(UpdateById query) {
        return Read.row(run.call("db.gen.replaceByIdGen", query));
    }

    /** removeById without schema : returns the removed row, {@code null} when there was none. */
    public JsonObject removeByIdGen(RemoveById query) {
        return Read.row(run.call("db.gen.removeByIdGen", query));
    }

    /**
     * removeByQuery without schema : removes every row {@code find} matches (without {@code find}, every
     * row). Returns {@code { deletedRowsCount }}, and {@code { deletedRows, deletedRowsCount, ids }} with
     * {@code returnData: true}.
     */
    public RemoveByQueryResult removeByQueryGen(RemoveByQuery query) {
        return RemoveByQueryResult.of(run.call("db.gen.removeByQueryGen", query));
    }

    /**
     * query without schema : rows matching {@code find}, with sort, skip, limit, select, deep, groupBy,
     * getTotalCount.
     */
    public List<JsonObject> queryGen(Query query) {
        return Read.rows(run.call("db.gen.queryGen", query));
    }

    /** queryByStream without schema : the rows given one by one to {@code each}. */
    public void queryByStreamGen(Query query, Rows each) {
        run.stream("db.gen.queryByStreamGen", query, each);
    }

    /** aggregate without schema (MongoDB) : the documents of the last stage of {@code aggregateQuery}. */
    public List<JsonObject> aggregateGen(Aggregate query) {
        return Read.rows(run.call("db.gen.aggregateGen", query));
    }

    /** count without schema : the rows {@code find} matches (without {@code find}, the whole table). */
    public long countGen(Count query) {
        return Read.whole(run.call("db.gen.countGen", query));
    }

    /** distinct without schema : the distinct values of a column, or combinations of several, as objects. */
    public List<JsonObject> distinctGen(Distinct query) {
        return Read.rows(run.call("db.gen.distinctGen", query));
    }

    /** distinctQuery without schema : the distinct values among the rows {@code find} matches. */
    public List<JsonObject> distinctQueryGen(Distinct query) {
        return Read.rows(run.call("db.gen.distinctQueryGen", query));
    }
}
