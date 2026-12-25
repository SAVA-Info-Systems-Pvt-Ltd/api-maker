import { IModelBase } from './IModelBase';

export interface IDBMigration extends IModelBase {
    name: string;
    label: string;
    dbMigrationScriptCode: string; // monaco editor code will be in this.
    dbMigrationScriptCodeJS: string; // JS code converted from TS will be in this.
    dbMigrationScriptCodeMap: string; // JS code converted from TS will be in this.
    /** The language of the code (`typescript`, `javascript`) : TypeScript when absent. */
    codeLanguage?: string;
    /** The runtime which runs the code (`node`, `bun`, `deno`) : the one of the settings of the sandboxes when absent. */
    codeRuntime?: string;
    dbMigrationTimeoutInMinutes: number;
    user: string; // _id of IUser
    active: boolean;
    order: number;

    // calculated property
    isDisable?: boolean;
    isCodeChange?: boolean;
    isScriptExecutedCalculated?: boolean;
}

export type IDBMigration_P = Partial<IDBMigration>;
export type IDBMigration_S = { [Property in keyof IDBMigration_P]: 1 | -1 };
