import { IModelBase } from './IModelBase';
import { IApiVersion } from './IApiVersion';

// used in sandbox.
export interface IUtilityClasses extends IModelBase {
    name?: string;
    folderPath?: string;
    utilityClassCode: string; // used in sandbox
    utilityClassCodeTD: string; // used in monaco editor
    utilityClassCodeJS: string; // used in sandbox
    utilityClassCodeMap: string; // used in sandbox
    versions: IApiVersion[];
    user: string; // _id of IUser
    /** The language the class is written in : TypeScript when absent. The code of that language uses the class. */
    codeLanguage?: string;

    // calculated fields.
    hasStackError?: boolean;
    utilPath?: string; // It is combination of folderPath + name
    isEdited: boolean;

    // monaco calculated properties
    viewState: any;
    cursorPosition: any;
}

export type IUtilityClasses_P = Partial<IUtilityClasses>;
export type IUtilityClasses_S = { [Property in keyof IUtilityClasses_P]: 1 | -1 };
