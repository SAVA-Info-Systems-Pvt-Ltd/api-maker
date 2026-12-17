// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;
import java.util.Map;

/**
 * One change of a list of the rows {@code arrayOperations} changes.
 *
 * <p>{@code new ArrayOperation("push", "tags")}
 */
public final class ArrayOperation extends Params<ArrayOperation> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public ArrayOperation() {
    }

    /** Made with what it is about : {@code operation}, {@code path}. A value which is null is left out. */
    public ArrayOperation(String operation, String path) {
        operation(operation);
        path(path);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public ArrayOperation(Map<String, ?> keys) {
        super(keys);
    }

    /** Type of array operation to perform. */
    public ArrayOperation operation(String operation) {
        return put("operation", operation);
    }

    /** Field path to the array being modified. */
    public ArrayOperation path(String path) {
        return put("path", path);
    }

    /** Data to push into the array ($push operation). */
    public ArrayOperation dataToPush(List<?> dataToPush) {
        return put("dataToPush", dataToPush);
    }

    /** {@code dataToPush}, given item after item. */
    public final ArrayOperation dataToPush(Object... dataToPush) {
        return put("dataToPush", listed(dataToPush));
    }

    /** Query to identify items to remove from array ($pull operation). */
    public ArrayOperation queryToRemove(Object queryToRemove) {
        return put("queryToRemove", queryToRemove);
    }

    /** Array of items to remove from array ($pullAll operation). */
    public ArrayOperation dataToPull(List<?> dataToPull) {
        return put("dataToPull", dataToPull);
    }

    /** {@code dataToPull}, given item after item. */
    public final ArrayOperation dataToPull(Object... dataToPull) {
        return put("dataToPull", listed(dataToPull));
    }

    /** Direction for pop operation. -1: Remove first element, 1: Remove last element. */
    public ArrayOperation direction(long direction) {
        return put("direction", direction);
    }

    /**
     * Position for inserting data in push operation. Used with $each operator when dataToPush is an
     * array.
     */
    public ArrayOperation position(long position) {
        return put("position", position);
    }

    /**
     * Number of elements to keep in array after push. Must be used with $each operator. Positive: Keep
     * first N elements, Negative: Keep last N elements.
     */
    public ArrayOperation slice(long slice) {
        return put("slice", slice);
    }

    /** Sort order to apply after push. Must be used with $each operator. */
    public ArrayOperation sort(long sort) {
        return put("sort", sort);
    }

    /** Object to be used with $set operator for updating array elements. */
    public ArrayOperation dataToSet(Object dataToSet) {
        return put("dataToSet", dataToSet);
    }

    /**
     * Array of filter objects for identifying specific array elements. Used with $set operator to
     * conditionally update array items.
     */
    public ArrayOperation arrayFilters(List<?> arrayFilters) {
        return put("arrayFilters", arrayFilters);
    }

    /** {@code arrayFilters}, given item after item. */
    public final ArrayOperation arrayFilters(Object... arrayFilters) {
        return put("arrayFilters", listed(arrayFilters));
    }

    /**
     * When true and value not found in $set operation, inserts new value.
     *
     * <p>Default : false
     */
    public ArrayOperation upsert(boolean upsert) {
        return put("upsert", upsert);
    }
}
