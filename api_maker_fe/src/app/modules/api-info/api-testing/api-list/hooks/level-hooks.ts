import { EHookType } from '../../../../../enums/shared/EHookType';
import { IApiHook } from '../../../../../interfaces/shared/models/IApiVersion';
import { ILevelHook, ILevelHooks, TLevelOfHook } from '../../../../../interfaces/shared/pages/api-list/ILevelHooks';

/*
 * The rows of the tabs "Pre Hooks" and "Post Hooks" of an API of a table : its own hooks, and the hooks of its
 * instance, its database and its table, which run for it too (ILevelHooks).
 */

/** A row of the list of the hooks of an API : one of its own hooks, or one of another level, which is only shown. */
export type THookRow = IApiHook & { levelHook?: ILevelHook };

/** What the page calls a level. */
export const LEVEL_LABELS: { [level in TLevelOfHook]: string } = {
    INSTANCE: 'Instance',
    DATABASE: 'Database',
    COLLECTION: 'Table',
};

/** Where a hook of a level is written and changed. */
export const LEVEL_CATEGORIES: { [level in TLevelOfHook]: string } = {
    INSTANCE: 'Instance Hooks',
    DATABASE: 'Database Hooks',
    COLLECTION: 'Collection Hooks',
};

/** The hooks of the other levels which run before an API (PRE_REQUEST) or after it (POST_REQUEST). */
export function levelHooksOf(levelHooks: ILevelHooks | undefined, hookType: EHookType): ILevelHook[] {
    if (!levelHooks) return [];
    return (hookType === EHookType.POST_REQUEST ? levelHooks.postHooks : levelHooks.preHooks) || [];
}

/**
 * The rows of the list of the hooks of an API, in the order the hooks run : before the API the ones of its instance,
 * its database and its table, then its own; after it its own, then the ones of the table, the database and the
 * instance. The hooks of the other levels are rows of their own ("levelHook"), the own hooks are the very objects
 * of the API : the list moves and edits them.
 */
export function hookRowsInRunOrder(own: IApiHook[], levelHooks: ILevelHooks | undefined, hookType: EHookType): THookRow[] {
    const others: THookRow[] = levelHooksOf(levelHooks, hookType).map(levelHook => ({
        _id: `${levelHook.level}:${levelHook._id}`,
        name: levelHook.name,
        isActive: levelHook.isActive,
        runOnNativeProcess: levelHook.runOnNativeProcess,
        groupNames: levelHook.groupNames,
        codeLanguage: levelHook.codeLanguage,
        codeRuntime: levelHook.codeRuntime,
        hookType: hookType === EHookType.POST_REQUEST ? 'post-hooks' : 'pre-hooks',
        levelHook,
    }));
    return hookType === EHookType.POST_REQUEST ? [...(own || []), ...others] : [...others, ...(own || [])];
}

/** How many hooks run before (or after) an API : its own and the ones of its other levels. */
export function hooksCount(own: IApiHook[] | undefined, levelHooks: ILevelHooks | undefined, hookType: EHookType): number {
    return (own?.length || 0) + levelHooksOf(levelHooks, hookType).length;
}

/** What a row of a hook of another level says when the pointer is over it. */
export function levelHookTooltip(levelHook: ILevelHook): string {
    const of = { INSTANCE: 'the instance', DATABASE: 'the database', COLLECTION: 'the table' }[levelHook.level];
    return `A hook of ${of} : it runs for every API of ${of}${levelHook.isActive === false ? ', when it is switched on' : ''}. `
        + `Change it in API Testing › ${LEVEL_CATEGORIES[levelHook.level]}.`;
}
