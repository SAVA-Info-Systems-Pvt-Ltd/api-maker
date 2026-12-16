export interface IDatabase {
    db: string;
    storageSize: number | string;

    // below fields are specific to mongodb and not available in other dbs.
    // things are in Bytes. need to divide by 1024 for KB
    collections: number;
    views: number;
    objects: number;
    avgObjSize: number;
    dataSize: number;
    numExtents: number;
    indexes: number;
    indexSize: number;
    fileSize: number;
    nsSizeMB: number;
    fsUsedSize: number;
    fsTotalSize: number;
    ok: number;

    // calculated field
    sizeUser: string;

    // manually added fields
    _id: string; // hash of instanceId + db
    instanceId: string;
    instanceName: string;
    databaseSettingIsCreated?: boolean;
    preHookCount?: number;
    postHookCount?: number;
}
