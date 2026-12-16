import { EAPICategory } from '../../enums/shared/EAPICategory';
import { EGitSyncType } from '../../enums/shared/git/EGitSyncType';
import { IAPIListTab } from '../../interfaces/shared/pages/api-list/IAPIListTab';

/** Which item in git a tab of the api testing screen is showing, and how to find its row. */
export interface IGitHistoryTabTarget {
    gitSyncType: EGitSyncType;
    itemId?: string;
    guid?: string;
    /** One hook of the row of hooks of "itemId" or "guid" : every hook is a folder of its own in git. */
    hookId?: string;
    name?: string;
    /** Used in the tooltip, e.g. "History of this scheduler". */
    label: string;
}

/**
 * The api testing screen builds its own descriptors of what it lists, so what is at hand differs per category: some
 * carry the guid of the row, the hooks carry the "_id" of the document their hooks live in.
 *
 * Everything which is not stored in git on its own (or which has its history on its own screen) answers null, and the
 * history button then hides itself. Shared by the tab header & by the hook dialog the tab opens, so both land on the
 * same item.
 */
export function getGitHistoryOfTab(tab: IAPIListTab): IGitHistoryTabTarget {
    const api = tab?.api;
    if (!api || !tab?.apiCategory) return null;

    switch (tab.apiCategory.id) {
    case EAPICategory.CUSTOM_APIS:
        return {
            gitSyncType: EGitSyncType.CUSTOM_APIS,
            guid: api.guid,
            name: api.name,
            label: 'API',
        };
    case EAPICategory.EVENTS:
        // The code of a listener is stored inside the folder of its event.
        return {
            gitSyncType: EGitSyncType.EVENTS,
            guid: api.guid,
            name: api.name,
            label: 'event',
        };
    case EAPICategory.SCHEDULERS:
        return {
            gitSyncType: EGitSyncType.SCHEDULERS,
            guid: api.guid,
            name: api.name,
            label: 'scheduler',
        };
    case EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE:
        return {
            gitSyncType: EGitSyncType.EVENTS_WS,
            guid: api.guid,
            name: api.name,
            label: 'WebSocket event',
        };
    case EAPICategory.MIGRATION_SCRIPT:
        return {
            gitSyncType: EGitSyncType.DB_MIGRATIONS,
            guid: api.guid,
            name: api.name,
            label: 'migration script',
        };
    case EAPICategory.PROCESS_INITIALIZER:
        return {
            gitSyncType: EGitSyncType.PROCESS_INITIALIZERS,
            guid: api.guid,
            name: api.name,
            label: 'process initializer',
        };
    case EAPICategory.TOKEN_GENERATORS:
        return {
            gitSyncType: EGitSyncType.AUTH_PROVIDERS,
            guid: api.guid,
            name: api.name,
            label: 'auth provider',
        };
    // The list of these categories shows the hooks themselves : "id" is the row of the hooks of the instance, the
    // database or the table, "_id" the hook, which is a folder of its own in git.
    case EAPICategory.INSTANCE_HOOKS:
        return {
            gitSyncType: EGitSyncType.INSTANCE_HOOKS,
            itemId: (<any>api).id,
            hookId: api._id,
            name: api.name,
            label: 'instance hook',
        };
    case EAPICategory.DATABASE_HOOKS:
        return {
            gitSyncType: EGitSyncType.DATABASE_HOOKS,
            itemId: (<any>api).id,
            hookId: api._id,
            name: api.name,
            label: 'database hook',
        };
    case EAPICategory.COLLECTION_HOOKS:
        return {
            gitSyncType: EGitSyncType.COLLECTION_HOOKS,
            itemId: (<any>api).id,
            hookId: api._id,
            name: api.name,
            label: 'collection hook',
        };
    case EAPICategory.SYSTEM_APIS:
        // The hooks of a system api are a row of their own, which only exists once they were saved.
        return {
            gitSyncType: EGitSyncType.SYSTEM_API_HOOKS,
            guid: api.guid,
            name: (<any>api).id,
            label: 'system API hook',
        };
    case EAPICategory.INSTANCES:
        return {
            gitSyncType: EGitSyncType.INSTANCE_API_HOOKS,
            guid: (<any>api).instanceApiHooksGuid,
            name: api.name,
            label: 'API hook',
        };
    default:
        return null;
    }
}
