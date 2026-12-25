import { IModelBase } from './IModelBase';

export interface IAuthProvider extends IModelBase {

    generatorType: ETokenGeneratorType;
    name: string;
    runOnNativeProcess?: boolean;

    dbTokenGeneratorCode: string; // monaco editor code will be in this.
    dbTokenGeneratorJS: string; // JS code converted from TS will be in this.
    dbTokenGeneratorMap: string; // JS code converted from TS will be in this.
    /** The language of the code (`typescript`, `javascript`) : TypeScript when absent. */
    codeLanguage?: string;
    /** The runtime which runs the code (`node`, `bun`, `deno`) : the one of the settings of the sandboxes when absent. */
    codeRuntime?: string;

    /**
     * return object of fields which we want to include in token.
     * It can be normal function or async function.
     * It will be executed everytime when token is generated on native process.
     * Execution should work as native custom API.
     */
    fieldsGeneratorFunCode: string;
    fieldsGeneratorFunJS: string;
    fieldsGeneratorFunMap: string;

    customTokenGeneratorFunCode: string;
    customTokenGeneratorFunJS: string;
    customTokenGeneratorFunMap: string;

    customTokenValidatorFunCode: string;
    customTokenValidatorFunJS: string;
    customTokenValidatorFunMap: string;

    testObj: any;

    user: string; // _id of IUser

    // IAuthTokenAMDB fields
    instance?: string;
    database?: string;
    collection?: string;
    table?: string;
    usernameColumn?: string;
    passwordColumn?: string;
    passwordChangedAtColumn?: string;
    groupsColumn?: string;
    countOfUsersForTesting?: number;
    condition?: any;
    sortUsersForTesting?: any;
    select?: any;
    expiresInSeconds?: number;

    // IAuthTokenAWS fields
    cognitoUserPoolId?: string;
    region?: string;
    tokenUse?: 'access' | 'id';
    tokenExpiration?: number;

    // IAuthTokenAzureAD fields
    appId?: string;
    tenant?: string;
    audience?: string;
    issuer?: string;
    maxRetries?: number;

    // IAuthTokenGoogle fields
    clientId?: string;

    // IAuthTokenGroupsProperties fields
    /** Field name in the token containing the unique user identifier. */
    sourceFieldOfUniqueId?: string;
    /** Database configuration for retrieving user groups/roles. */
    groupsDataSource?: {
        /** Database instance name. */
        instance: string;
        /** Database name. */
        database: string;
        /** Collection name (MongoDB). */
        collection?: string;
        /** Table name (SQL databases). */
        table?: string;
        /** Column matching the unique user identifier. */
        targetFieldForUniqueId: string;
        /** Column containing group/role assignments. */
        groupsColumn: string;
        /** Fields to select from the groups table. */
        select?: any;
    };
}

export type IAuthProvider_P = Partial<IAuthProvider>;
export type IAuthProvider_S = { [Property in keyof IAuthProvider_P]: 1 | -1 };

export enum ETokenGeneratorType {
    DB_TOKEN_GENERATOR = 'DB_TOKEN_GENERATOR',
    CUSTOM_TOKEN_GENERATOR = 'CUSTOM_TOKEN_GENERATOR',
    AWS = 'AWS',
    GOOGLE = 'GOOGLE',
    AZURE = 'AZURE',
    /** The users of a project moved from Supabase : checked with the project's keys (`g.req.auth.authSupabase`). */
    SUPABASE = 'SUPABASE',
}
