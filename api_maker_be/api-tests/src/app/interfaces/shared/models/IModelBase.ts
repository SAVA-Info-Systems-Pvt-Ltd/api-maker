export interface IModelBase {
    _id?: string;
    guid?: string;
    // _idOriginal?: string; // original _id
    active?: boolean;
    user: string; // _id of IUser
    createdAt?: Date;
    updatedAt?: Date;
    __v?: any;
}
