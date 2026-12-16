export interface IMySqlSavedRes {
    affectedRows: number;
    insertId: number;

    fieldCount: number;
    serverStatus: number;
    warningCount: number;
    message: string;
    protocol41: boolean;
    changedRows: number;
}

export enum EMysqlSaveOutputType {
    object = 'object',
    array = 'array',
}
