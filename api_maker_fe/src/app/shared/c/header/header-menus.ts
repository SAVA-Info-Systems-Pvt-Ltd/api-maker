import { dashBands, TDashBand } from '../../../modules/dashboard/am-welcome/dash-bands';
import { EDashSection, IDashPage } from '../../../modules/dashboard/am-welcome/page-registry';

/** Colour of a menu : the one of its section on the dashboard and on the website, or the brand pair (menus of the root user). */
export type THdrAccent = TDashBand | 'brand';

/**
 * A menu of the bar. For admins and developers the menus are the five columns of the welcome dashboard (dash-bands.ts) :
 * Development, Testing, Deployment, Security, Maintenance. Same pages in the same order, same colours, so a page is found
 * at the same place in both. A menu is its column laid on its side : the large pages with their description on the left,
 * the list of the other pages on the right.
 */
export interface IHeaderMenu {
    /** Name of the menu, shown on its button (and its `data-menu`). */
    key: string;
    /** Its name on the button when the window is too narrow for five whole names. */
    short?: string;
    faIcon: string;
    accent: THdrAccent;
    /** Columns of the large pages (1 : one under the other) and of the list of the others. */
    tileCols: number;
    listCols: number;
    /** Large pages, with their description. */
    tiles: IDashPage[];
    /** The list of the other pages. */
    more: IDashPage[];
}

/** A list longer than this reads in two columns : beside four large pages, one column holds about this many rows. */
export const LIST_ROWS = 8;

/** The menus of an admin or a developer : the columns of the dashboard, filled with the pages the person can open. */
export function bandMenus(pages: IDashPage[]): IHeaderMenu[] {
    return dashBands(pages).map((band) => ({
        key: band.name,
        short: band.short,
        faIcon: band.faIcon,
        accent: band.key,
        tileCols: 1,
        listCols: band.more.length > LIST_ROWS ? 2 : 1,
        tiles: band.tiles,
        more: band.more,
    }));
}

/** Menus of the root user : its pages are not on the welcome dashboard. */
export const ROOT_MENUS: IHeaderMenu[] = [
    {
        key: 'Accounts',
        faIcon: 'fas fa-users',
        accent: 'brand',
        tileCols: 1,
        listCols: 1,
        tiles: [{
            label: 'Admin Users',
            section: EDashSection.SECURITY,
            size: 'lg',
            description: 'The admin accounts of this server and their API paths.',
            route: '/accounts/admin-users',
            faIcon: 'fas fa-user-shield',
        }],
        more: [],
    },
    {
        key: 'Settings',
        faIcon: 'fas fa-tools',
        accent: 'brand',
        tileCols: 2,
        listCols: 1,
        tiles: [
            {
                label: 'Deployment Settings',
                section: EDashSection.OPERATIONS,
                size: 'lg',
                description: 'Logs, Redis, tokens, secrets, sandboxes and limits of every server. Export and import.',
                route: '/root-settings/deployment-settings',
                faIcon: 'fas fa-rocket',
            },
            {
                label: 'Security Settings',
                section: EDashSection.SECURITY,
                size: 'lg',
                description: 'Two-step login and the rules of the codes.',
                route: '/root-settings/security-settings',
                faIcon: 'fas fa-shield-alt',
            },
        ],
        more: [],
    },
];
