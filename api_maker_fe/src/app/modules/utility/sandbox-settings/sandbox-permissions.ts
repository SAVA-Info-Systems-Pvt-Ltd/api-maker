import { ISandboxPermissionInfo, ISandboxPermissions } from '../../../interfaces/shared/models/ISandbox';

/**
 * The permissions of Deno as the pages edit them (`settings.sandbox.environments.javascript.….permissions`, and
 * `settings.sandbox.edgeFunctions.permissions`) : `sandbox_permissions` of api_maker_be reads them the same way.
 */

/** How much of a permission is allowed : all of it, only what a list names, nothing. */
export type TPermissionState = 'all' | 'some' | 'none';

/** Whose permissions they are : what is allowed when nothing is said is another thing for each. */
export type TPermissionsOf = 'code' | 'functions';

/** The entries a person typed : separated by commas or lines, each once. */
export function entriesOf(text: string): string[] {
    return [...new Set((text || '').split(/[,\r\n]+/).map(one => one.trim()).filter(Boolean))];
}

/** What is allowed of a permission when the account says nothing of it. */
export function defaultStateOf(info: ISandboxPermissionInfo, of: TPermissionsOf): TPermissionState {
    return (of === 'functions' ? info.functions : info.code) ? 'all' : 'none';
}

/** Whether the account says something of a permission. */
export function isSaid(permissions: ISandboxPermissions, name: string): boolean {
    return permissions?.[name] !== undefined && permissions[name] !== null;
}

/** How much of a permission is allowed : what the account says, else the default. */
export function stateOf(permissions: ISandboxPermissions, info: ISandboxPermissionInfo, of: TPermissionsOf): TPermissionState {
    if (!isSaid(permissions, info.name)) return defaultStateOf(info, of);
    const said = permissions[info.name];
    return Array.isArray(said) ? 'some' : said ? 'all' : 'none';
}

/** The permissions with another answer for one of them : the default is not said, so that it stays the default. */
export function withState(permissions: ISandboxPermissions, info: ISandboxPermissionInfo, of: TPermissionsOf, state: TPermissionState, entries: string[] = []): ISandboxPermissions {
    const changed = { ...(permissions || {}) };
    if (state === 'some') changed[info.name] = entries;
    else if (state === defaultStateOf(info, of)) delete changed[info.name];
    else changed[info.name] = state === 'all';
    return changed;
}

/** The permissions as they are saved : by their names, a list without an entry allows nothing. Nothing when nothing is said. */
export function cleanPermissions(permissions: ISandboxPermissions): ISandboxPermissions | undefined {
    const clean: ISandboxPermissions = {};
    for (const name of Object.keys(permissions || {}).sort()) {
        if (!isSaid(permissions, name)) continue;
        const said = permissions[name];
        clean[name] = Array.isArray(said) && !said.length ? false : said;
    }
    return Object.keys(clean).length ? clean : undefined;
}
