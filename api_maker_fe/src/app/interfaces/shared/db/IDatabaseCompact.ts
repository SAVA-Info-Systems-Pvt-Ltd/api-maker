/**
 * Storage numbers of a single collection. `*Before` values are always filled, `*After` values only
 * once a compact run happened. All sizes are in bytes.
 */
export interface ICollectionCompactStat {
    name: string;
    /** The database of the collection : only in the report of a whole instance. */
    database?: string;

    documentCount: number;
    dataSize: number;

    storageSizeBefore: number;
    freeStorageSizeBefore: number;
    totalIndexSizeBefore: number;

    // below fields are filled only after a compact run.
    storageSizeAfter?: number;
    freeStorageSizeAfter?: number;
    totalIndexSizeAfter?: number;
    freedBytes?: number;
    freedPercentage?: number;

    /** false when the compact command (or the stats read) failed for this collection. */
    success?: boolean;
    /** Set when the collection cannot be compacted at all. e.g. views & system collections. */
    skippedReason?: string;
    error?: string;
}

export interface IDatabaseCompactReport {
    instanceName: string;
    database: string;

    collections: ICollectionCompactStat[];

    totalStorageSizeBefore: number;
    totalStorageSizeAfter: number;
    totalFreedBytes: number;
    totalFreedPercentage: number;

    /** false = stats only, which is what the dialog loads when it opens. true = compact was executed. */
    isCompacted: boolean;
    compactedCount: number;
    failedCount: number;
    skippedCount: number;

    durationMS: number;
}

/** The totals of one database in the report of a whole instance. */
export interface IInstanceCompactDatabase {
    name: string;

    collectionCount?: number;
    totalStorageSizeBefore?: number;
    totalStorageSizeAfter?: number;
    totalFreedBytes?: number;
    totalFreedPercentage?: number;
    compactedCount?: number;
    failedCount?: number;
    skippedCount?: number;

    /** Set for the databases of MongoDB itself (admin, config, local), which are never compacted. */
    skippedReason?: string;
    /** false when the collections of the database could not be read or compacted at all. */
    success?: boolean;
    error?: string;
}

/**
 * The compact of every database of an instance : the same totals as a database, over the collections of every
 * database (each with its `database`), and the totals of each database.
 */
export interface IInstanceCompactReport extends Omit<IDatabaseCompactReport, 'database'> {
    databases: IInstanceCompactDatabase[];
    databaseCount: number;
    failedDatabaseCount: number;
}
