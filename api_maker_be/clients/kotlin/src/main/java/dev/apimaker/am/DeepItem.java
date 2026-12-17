// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * One item of {@code deep} : the column whose id is replaced by the row it names.
 *
 * <p>{@code new DeepItem("customer_id")}
 */
public final class DeepItem extends Params<DeepItem> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public DeepItem() {
    }

    /** Made with what it is about : {@code s_key}. A value which is null is left out. */
    public DeepItem(String sKey) {
        sKey(sKey);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public DeepItem(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * The column of this table which holds the id of the related row (the source key). Required.
     *
     * <p>Required.
     */
    public DeepItem sKey(String sKey) {
        return put("s_key", sKey);
    }

    /**
     * Source column for virtual field deep population. Specifies which column value is used to compare
     * with t_keyColumnVirtualLinker in the target collection.
     */
    public DeepItem sKeyColumnVirtualLinker(String sKeyColumnVirtualLinker) {
        return put("s_keyColumnVirtualLinker", sKeyColumnVirtualLinker);
    }

    /** Instance of the related table. The one of this table when absent. */
    public DeepItem tInstance(String tInstance) {
        return put("t_instance", tInstance);
    }

    /** Database of the related table. The one of this table when absent. */
    public DeepItem tDb(String tDb) {
        return put("t_db", tDb);
    }

    /** The related table or collection. Not needed when the schema of {@code s_key} names it. */
    public DeepItem tCol(String tCol) {
        return put("t_col", tCol);
    }

    /** The column of the related table to match. Its primary key when absent. */
    public DeepItem tKey(String tKey) {
        return put("t_key", tKey);
    }

    /** Column in target table that holds data linking to the current table. */
    public DeepItem tKeyColumnVirtualLinker(String tKeyColumnVirtualLinker) {
        return put("t_keyColumnVirtualLinker", tKeyColumnVirtualLinker);
    }

    /** Nested deep population configuration. */
    public DeepItem deep(Object deep) {
        return put("deep", deep);
    }

    /** Fields to select from the populated data. */
    public DeepItem select(Object select) {
        return put("select", select);
    }

    /** When true, populates as an array of objects; otherwise as a single object. */
    public DeepItem isMultiple(boolean isMultiple) {
        return put("isMultiple", isMultiple);
    }

    /** Filter criteria for the populated data. */
    public DeepItem find(Object find) {
        return put("find", find);
    }

    /** Sort order for the populated data. */
    public DeepItem sort(Object sort) {
        return put("sort", sort);
    }

    /**
     * Number of records to skip in the populated data. Note: Cannot be directly supported in queries
     * because all IDs are fetched at once. Skip and limit are processed while setting multiple data.
     */
    public DeepItem skip(long skip) {
        return put("skip", skip);
    }

    /**
     * Maximum number of records in the populated data. Note: Cannot be directly supported in queries
     * because all IDs are fetched at once. Skip and limit are processed while setting multiple data.
     */
    public DeepItem limit(long limit) {
        return put("limit", limit);
    }

    /**
     * Data fetching strategy for virtual fields (isVirtualField: true).
     *
     * <p>- {@code chunk}: Fetches data in chunks from database (default method with chunk size = 1000)
     *
     * <p>- {@code one_by_one}: Fetches nested data individually for each object (use when applying limit
     * &amp; skip with large datasets)
     */
    public DeepItem fetchingTechnique(String fetchingTechnique) {
        return put("fetchingTechnique", fetchingTechnique);
    }

    /**
     * Configuration options for the fetching technique. Only applicable when field has isVirtualField:
     * true in schema.
     */
    public DeepItem fetchingTechniqueSettings(Map<String, ?> fetchingTechniqueSettings) {
        return put("fetchingTechniqueSettings", fetchingTechniqueSettings);
    }
}
