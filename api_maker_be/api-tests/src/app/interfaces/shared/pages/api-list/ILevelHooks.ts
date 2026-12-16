/**
 * The hooks of the instance, of the database and of the table of an API of a table, which run for that API too (and
 * for every other API of the table) : the list of the APIs of a table says them (`levelHooks`, backend :
 * `crates/am-core/src/sites/api_docs.rs`, `level_hooks_of`), in the order they run. They are written in the categories
 * "Instance Hooks", "Database Hooks" and "Collection Hooks" of API Testing, the tabs of the hooks of an API show them.
 */
export type TLevelOfHook = 'INSTANCE' | 'DATABASE' | 'COLLECTION';

/** A hook of another level ([`TLevelOfHook`]) : what its list shows of it, never its code. */
export interface ILevelHook {
    level: TLevelOfHook;
    _id: string;
    name: string;
    isActive?: boolean;
    runOnNativeProcess?: boolean;
    groupNames?: string[];
    codeLanguage?: string;
    codeRuntime?: string;
    /** The row of hooks the hook is kept in, and its guid. */
    documentId?: string;
    guid?: string;
}

/** The hooks of the other levels of an API : before it, after it, in the order they run. */
export interface ILevelHooks {
    preHooks: ILevelHook[];
    postHooks: ILevelHook[];
}
