import { dashSectionOf, EDashSection, IDashPage } from './page-registry';

/**
 * The five sections of the welcome dashboard : the ones of the website (home hero) and of tools_arrangement.csv at the
 * root of API_Maker_Full : Development, Testing, Deployment, Security, Maintenance. Each one is a column of the dashboard.
 *
 * The dashboard and the menus of the top bar read this file (header-menus.ts : one menu per column, same pages in the same
 * order), so a page sits in the same section in both, in the same colour. The ⌘K palette keeps the sections of the
 * registry (page-registry.ts).
 *
 * Each column opens with its most used pages, large and with their description (`featured`), then a list of the other
 * ones (`pages`). Pages are named by their label in the registry. A page of the registry which no column names still
 * shows : at the end of the list of the column of its section (FALLBACK), so a new page is never lost.
 */
export type TDashBand = 'development' | 'testing' | 'deployment' | 'security' | 'maintenance';

export interface IDashBandDef {
    key: TDashBand;
    /** Title of the column, the name of the section on the website. */
    name: string;
    /** Label of its tab on a phone, where five full names do not fit. */
    short: string;
    /** One line under the title : the words of the website. */
    text: string;
    /** Font Awesome 5 glyph of the section. */
    faIcon: string;
    /** Labels of the pages shown large at the top of the column, in this order. */
    featured: string[];
    /** Labels of the other pages of the column, in this order. */
    pages: string[];
}

/** A column of the dashboard, filled with the pages a person can open. */
export interface IDashBand {
    key: TDashBand;
    name: string;
    short: string;
    text: string;
    faIcon: string;
    /** Large pages at the top, with their description. */
    tiles: IDashPage[];
    /** The list under them. */
    more: IDashPage[];
    /** Pages in the column. */
    count: number;
}

/** A column always opens with at least this many large pages : the first of its list move up when some are hidden. */
export const MIN_FEATURED = 2;

export const DASH_BANDS: IDashBandDef[] = [
    {
        key: 'development',
        name: 'Development',
        short: 'Develop',
        text: 'APIs without the plumbing',
        faIcon: 'fas fa-code',
        featured: ['Instance API (DB API)', 'Custom API', 'Utility Classes', 'Schedulers'],
        // Two columns in a wide window : code and its runtime first, then websites, data, languages and docs.
        pages: [
            // Shown to the account of a project moved from Supabase only.
            'Supabase',
            'System API',
            'Initializers',
            'Events',
            'WebSockets',
            'SSR Websites',
            'ER Diagram',
            'Database Migration',
            'Auto Increments',
            'Redis Dashboard',
            'Generated Interfaces',
        ],
    },
    {
        key: 'testing',
        name: 'Testing',
        short: 'Test',
        text: 'Try every change before it ships',
        faIcon: 'fas fa-flask',
        featured: ['API Testing', 'Test Cases'],
        pages: ['Dev Account'],
    },
    {
        key: 'deployment',
        name: 'Deployment',
        short: 'Deploy',
        text: 'From one computer to a cluster',
        faIcon: 'fas fa-cloud-upload-alt',
        featured: ['Git Integration', 'Servers'],
        pages: ['CI/CD Integration', 'Database Installer', 'Sandbox Settings', 'Upgrade/Downgrade Engine'],
    },
    {
        key: 'security',
        name: 'Security',
        short: 'Secure',
        text: 'Every API and every line',
        faIcon: 'fas fa-shield-alt',
        featured: ['APIs Security Report & Actions', 'API Group Permissions', 'API User Permissions'],
        pages: ['Secret Management', 'Auth Providers'],
    },
    {
        key: 'maintenance',
        name: 'Maintenance',
        short: 'Maintain',
        text: 'Watched, tuned and backed up',
        faIcon: 'fas fa-tools',
        featured: ['Log Profile', 'Log Explorer'],
        pages: ['Native Process Logs'],
    },
];

/** Column of a page which no column names, by the section of the registry. Docs links and deprecated pages have none. */
const FALLBACK: Partial<Record<EDashSection, TDashBand>> = {
    [EDashSection.BUILD]: 'development',
    [EDashSection.DATABASE]: 'development',
    [EDashSection.SECURITY]: 'security',
    [EDashSection.OPERATIONS]: 'maintenance',
};

/** The column a page of the registry goes to on the dashboard, `undefined` for the docs links and the deprecated pages. */
export function dashBandOf(page: IDashPage): TDashBand | undefined {
    const home = FALLBACK[dashSectionOf(page)];
    if (!home) return undefined;
    return DASH_BANDS.find((band) => band.featured.includes(page.label) || band.pages.includes(page.label))?.key ?? home;
}

/** Name of the column of a page (Development…), the menu of the top bar it is in : `undefined` for the docs links and the deprecated pages. */
export function dashBandNameOf(page: IDashPage): string | undefined {
    const key = dashBandOf(page);
    return key ? DASH_BANDS.find((band) => band.key === key)?.name : undefined;
}

/**
 * The columns of the dashboard, in the order of DASH_BANDS, filled from the given pages (the ones a person can open).
 * A column without any page is left out.
 */
export function dashBands(pages: IDashPage[]): IDashBand[] {
    return DASH_BANDS.map(({ featured, pages: listed, ...band }) => {
        const own = pages.filter((page) => dashBandOf(page) === band.key);
        const pick = (labels: string[]) => labels
            .map((label) => own.find((page) => page.label === label))
            .filter((page): page is IDashPage => !!page);
        const named = new Set([...featured, ...listed]);
        let tiles = pick(featured);
        let more = pick(listed).concat(own.filter((page) => !named.has(page.label)));
        const lift = Math.max(0, MIN_FEATURED - tiles.length);
        tiles = tiles.concat(more.slice(0, lift));
        more = more.slice(lift);
        return { ...band, tiles, more, count: tiles.length + more.length };
    }).filter((band) => band.count > 0);
}
