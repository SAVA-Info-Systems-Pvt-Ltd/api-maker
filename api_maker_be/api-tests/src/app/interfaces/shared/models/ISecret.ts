import { IModelBase } from './IModelBase';

export interface ISecret extends IModelBase {
    name: string;
    keysCode: string; // monaco editor code will be in this.
    keys: string;
    user: string; // _id of IUser
    isDefault: boolean;

    // calculated property
    keysCodeJS: string; // JS code transpiled from TS
    keysCodeMap: string;
    keysParsedObj?: any; // decrypted and parsed object.
    apiPath?: string; // used in operate api maker using api
}

export type ISecret_P = Partial<ISecret>;
export type ISecret_S = { [Property in keyof ISecret_P]: 1 | -1 };
