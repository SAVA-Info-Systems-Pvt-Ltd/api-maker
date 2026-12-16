// The tabs of the response of API Testing. tests/api-testing/response-tabs.test.js reads this file in node.
import { EAPICategory } from '../../../../enums/shared/EAPICategory';

/** The places of the tabs of the response (PrimeNG selects by place). */
export const RESPONSE_TABS = {
    response: 0,
    logs: 1,
    docs: 2,
    apiDocs: 3,
};

/** The kinds of APIs whose code editor shows the code of the item chosen. */
const SHOW_CODE: string[] = [
    EAPICategory.CUSTOM_APIS,
    EAPICategory.EVENTS,
    EAPICategory.SCHEDULERS,
    EAPICategory.PROCESS_INITIALIZER,
    EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE,
    EAPICategory.MIGRATION_SCRIPT,
    EAPICategory.INSTANCE_HOOKS,
    EAPICategory.DATABASE_HOOKS,
    EAPICategory.COLLECTION_HOOKS,
    EAPICategory.TOKEN_GENERATORS,
];
/** The kinds of APIs without code of their own, whose code editor shows the code of the hook which is tried. */
const SHOW_HOOK_CODE: string[] = [
    EAPICategory.INSTANCES,
    EAPICategory.SYSTEM_APIS,
];

/** What a tab of API Testing says of the code it shows. */
export interface ICodeOfTab {
    api?: unknown;
    apiCategory?: { id?: string };
    testHook?: boolean;
}

/** Whether the code editor of a tab shows code : an item chosen, of a kind which holds code, or a hook tried. */
export function showsCode(tab: ICodeOfTab | null | undefined): boolean {
    const category = tab?.apiCategory?.id;
    if (!tab?.api || !category) return false;
    return SHOW_CODE.includes(category) || (!!tab.testHook && SHOW_HOOK_CODE.includes(category));
}
