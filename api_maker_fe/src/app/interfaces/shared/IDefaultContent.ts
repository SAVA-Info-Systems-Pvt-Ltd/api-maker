import { EAPICategory } from '../../enums/shared/EAPICategory';

/**
 * Query parameters of "get-default-content" API.
 * Properties other than apiCategory are optional, they are used to generate default value of "name".
 */
export interface IDefaultContentQuery {
    apiCategory: EAPICategory;
    user?: string; // _id of IUser. Used to keep generated name unique for that user.
    instanceName?: string;
    databaseName?: string;
    collectionName?: string;
    apiId?: string;
    /** The language the code is asked in (a `codeLanguage`) : TypeScript when none is named. */
    language?: string;
    /** The name of a utility class, and its folder : its default code in another language says how it is imported. */
    className?: string;
    folderPath?: string;
}

export type IDefaultContentQuery_P = Partial<Omit<IDefaultContentQuery, 'apiCategory'>>;

/**
 * Response of "get-default-content" API for items which are stored with a name in git.
 * Other categories return the code string directly.
 */
export interface IDefaultContent {
    code: string;
    name: string;
}
