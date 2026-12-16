import { IModelBase } from './IModelBase';

export interface IIndexCreateLogs extends IModelBase {
    name: string; // Index name

    instanceName: string;
    databaseNameEnv: string;
    collectionName: string;
    indexOperation: EIndexOperation;
    indexOperationDate: Date;

    // MongoDB Fields
    isUniqueIndexMongo: boolean;

    // MySQL | MariaDB Fields
    indexTypeMySQL: EIndexTypeMySQL;
    indexMethodMySQL: EIndexMethodMySQL;

    // PostgreSQL Fields
    indexTypePostgreSQL: EIndexTypePostgreSQL;
    isUniqueIndexPostgreSQL: boolean;

    fields: IIndexObjFields[];


    // calculated properties
    idc?: string;
    indexOperationDateDisplay?: string;
    fieldsDisplay?: string;
}

export interface IIndexObjFields {
    _id: string;
    fieldName: string;
    indexOrderMongo?: EIndexOrderMongo;
    indexOrderMySQL?: EIndexOrderMySQL;
    indexOrderPostgreSQL?: EIndexOrderPostgreSQL;
    indexNullOrderPostgreSQL?: EIndexNullOrderPostgreSQL;
}

export enum EIndexOperation {
    CREATE = 'CREATE',
    DELETE = 'DELETE',
}

export enum EIndexOrderMongo {
    ascending = 'ascending',
    descending = 'descending',
    hashed = 'hashed',
    text = 'text',
}

export enum EIndexOrderMySQL {
    ASC = 'ASC',
    DESC = 'DESC',
}

export enum EIndexOrderPostgreSQL {
    ASC = 'ASC',
    DESC = 'DESC',
}

export enum EIndexNullOrderPostgreSQL {
    NULL_LAST = 'NULLS LAST',
    NULL_First = 'NULLS FIRST',
}

export enum EIndexTypeMySQL {
    FULLTEXT = 'FULLTEXT',
    NORMAL = 'NORMAL',
    SPATIAL = 'SPATIAL',
    UNIQUE = 'UNIQUE',
}

export enum EIndexMethodMySQL {
    BTREE = 'BTREE',
    HASH = 'HASH',
    RTREE = 'RTREE',
}

export enum EIndexTypePostgreSQL {
    btree = 'btree',
    hash = 'hash',
    gist = 'gist',
    gin = 'gin',
    spgist = 'spgist',
    brin = 'brin',
}

export type IIndexCreateLogs_P = Partial<IIndexCreateLogs>;
export type IIndexCreateLogs_S = { [Property in keyof IIndexCreateLogs_P]: 1 | -1 };
