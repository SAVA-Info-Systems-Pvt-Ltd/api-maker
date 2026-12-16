import { ISchemaProperty } from '../../../../../assets/schema-types/types';

export interface IMongoSchemaRes extends ISchemaProperty {
    // has_duplicates: boolean;
    // path: string;
    // unique: number;
    // total_count: number;
    // count: number;

    name?: string; // name of the field, not of the schema. Check "schemaName" for name of the schema.
    bsonType?: EBsonType; // it will be inside types only
    type?: EBsonType | EBsonType[];
    types?: IMongoSchemaRes[];
    fields?: IMongoSchemaRes[];
    fieldsString?: string; // string to use in monaco editor

    // Only given at root level of "get-schema" response, not inside "fields" or "types".
    schemaName?: string; // Default value of "name" of ISchema. It is folder name of the schema in git.

    // MongoDB specific fields
    probability?: number;
    isDBTypeSupportedByAM?: boolean; // ex: It will be false in case of mysql -> geometry, it is not supported by AM
    originalDBType?: string; // It will have original database type
    udtName?: string; // PostgreSQL : the type of a 'USER-DEFINED' column (geometry, an enum...), its udt_name.
    dbMaxLength?: number; // Declared length of a SQL column as the catalog gives it, -1 for varchar(max) and its kind. Not a validation.
}

export enum EBsonType {
    Array = 'Array',
    Document = 'Document',
    String = 'String',
    ObjectId = 'ObjectId',
    Number = 'Number',
    Date = 'Date',
    Boolean = 'Boolean',
    Undefined = 'Undefined',
    Null = 'Null',
}
