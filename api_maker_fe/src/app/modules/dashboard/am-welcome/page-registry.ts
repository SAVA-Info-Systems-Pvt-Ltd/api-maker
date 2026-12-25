import { EUserType } from '../../../enums/shared/EUserType';

/**
 * A single navigable destination shown on the welcome dashboard, in the menus of the top bar AND
 * searchable from the global Cmd/Ctrl+K palette. This is the single source of truth for all three:
 * the dashboard and the menus render from it (in the columns of dash-bands.ts), and the command
 * palette indexes the same list.
 */
export interface IDashPage {
    /** Display label, e.g. "Custom API". */
    label: string;
    /** Shorter label for the lists of less used pages ('sm'), where the room is small : `label` everywhere else. */
    short?: string;
    /** Section the page belongs to (groups the palette results ; the column of a page dash-bands.ts does not name). A deprecated page is listed under "Deprecated Features" instead : see dashSectionOf(). */
    section: EDashSection;
    /**
     * Room the page gets in its dashboard panel :
     * 'lg' = wide tile with its description (the pages opened most), 'md' = tile (default),
     * 'sm' = an entry of the panel's list of less used pages.
     */
    size?: TDashPageSize;
    /** One line saying what the page is for : shown on a wide tile, and as the tooltip of the other ones. */
    description?: string;
    /** Router link (internal) — used with [routerLink]. Mutually used with `href` for external. */
    route?: string;
    /** External / asset URL (opens in a new tab), e.g. docs, swagger, youtube. */
    href?: string;
    /** Asset path of the tile icon (.svg, auto-swapped to -light.svg in light mode). */
    icon?: string;
    /** Font-Awesome class for tiles that use an FA glyph instead of an SVG (Redis, Learn, Docs). */
    faIcon?: string;
    /** Extra search keywords/synonyms that should match this page in search. */
    keywords?: string[];
    /** Small badge text, e.g. "new" / "deprecated". */
    badge?: string;
    /** Badge style variant (drives its colour). Defaults to 'new'. */
    badgeType?: 'new' | 'deprecated';
    /** Optional tooltip shown on hover (e.g. a deprecation note). */
    tooltip?: string;
    /** Visibility predicate — hidden tiles/results when it returns false. */
    visible?: (ctx: IDashPageCtx) => boolean;
}

export type TDashPageSize = 'lg' | 'md' | 'sm';

/** Context passed to a page's `visible` predicate (mirrors the old *ngIf guards). */
export interface IDashPageCtx {
    extensions: boolean;
    userType: EUserType | undefined;
    /** The account is the one of the project of Supabase this server runs : it has the Supabase section. */
    supabase?: boolean;
}

/** Whether an account (its path) is the one of the project of Supabase the server runs (`backendSettings.supabase`). */
export function supabaseShown(settings: { supabase?: { adminPath?: string } } | undefined, userPath: string | undefined): boolean {
    const adminPath = settings?.supabase?.adminPath;
    return !!adminPath && !!userPath && adminPath === userPath;
}

export enum EDashSection {
    BUILD = 'APIs & Logic',
    SECURITY = 'Security',
    DATABASE = 'Database',
    OPERATIONS = 'Operations',
    /** Links which leave the admin panel : listed next to the search of the dashboard, not in a panel. */
    RESOURCES = 'Docs & Learning',
    /** Home of no page : every page with the "deprecated" badge is listed here instead of its own section. */
    DEPRECATED = 'Deprecated Features',
}

/**
 * A section of the registry : a group of the results of the ⌘K palette. The dashboard and the menus of the top bar show
 * the five sections of the website instead (dash-bands.ts), which place a page no column names by its section here.
 */
export interface IDashSection {
    key: EDashSection;
    faIcon: string;
}

const ICONS = '/assets/images/icons';
const LOGOS = '/assets/brand';

/**
 * Ordered list of every navigable page. Order is preserved for the dashboard layout :
 * inside a section the tiles come in this order, and so do the entries of its list.
 */
export const DASH_PAGES: IDashPage[] = [
    // ---- APIs & Logic ----
    {
        // The account of a project moved from Supabase only : its section, a page of tiles of its own.
        label: 'Supabase',
        section: EDashSection.BUILD,
        size: 'lg',
        description: 'Your project moved from Supabase : keys, auth, storage, functions, mail and more.',
        route: '/supabase/home',
        icon: `${ICONS}/supabase.svg`,
        badge: 'new',
        keywords: ['supabase', 'moved', 'migration', 'project', 'keys', 'auth', 'users', 'storage', 'buckets', 's3', 'edge functions', 'functions', 'realtime', 'secrets', 'mail', 'mailpit', 'import report', 'policies', 'rls', 'webhooks', 'shadow mode'],
        visible: (c) => !!c.supabase,
    },
    {
        label: 'Instance API (DB API)',
        section: EDashSection.BUILD,
        size: 'lg',
        description: 'REST APIs for every table of your databases.',
        route: '/api-info/db-cell/layout',
        icon: `${ICONS}/database.svg`,
        keywords: ['database api', 'db api', 'instance', 'collection', 'table', 'schema'],
    },
    {
        label: 'Custom API',
        section: EDashSection.BUILD,
        size: 'lg',
        description: 'Your own REST endpoints, written in your language.',
        route: '/api-info/custom-api',
        icon: `${ICONS}/custom.svg`,
        keywords: ['functions', 'custom endpoint'],
    },
    {
        label: 'SSR Websites',
        section: EDashSection.BUILD,
        size: 'lg',
        description: 'Websites in TSX, rendered by the server.',
        route: '/ssr-websites/list',
        icon: `${ICONS}/ssr-websites.svg`,
        badge: 'new',
        keywords: ['ssr', 'website', 'websites', 'pages', 'tsx', 'jsx', 'server side rendering', 'html', 'frontend', 'landing page', 'blog', 'shop', 'templates', 'ui libraries', 'bootstrap', 'tailwind'],
    },
    {
        label: 'System API',
        section: EDashSection.BUILD,
        description: 'Ready APIs for encryption, hashing, secrets, Redis, tokens and events.',
        route: '/api-info/system-api/layout',
        icon: `${ICONS}/systems.svg`,
        keywords: ['system'],
    },
    {
        label: 'Events',
        section: EDashSection.BUILD,
        description: 'Listeners which run your code after API calls and your own events.',
        route: '/api-info/am-events/layout-tree',
        icon: `${ICONS}/event.svg`,
        keywords: ['am events', 'triggers', 'listeners'],
    },
    {
        label: 'Schedulers',
        section: EDashSection.BUILD,
        description: 'Run code on intervals or cron expressions.',
        route: '/api-info/schedulers/scheduler-layout',
        icon: `${ICONS}/schedulers.svg`,
        keywords: ['cron', 'jobs', 'schedule'],
    },
    {
        label: 'WebSockets',
        section: EDashSection.BUILD,
        description: 'Live updates your apps receive over WebSocket.',
        route: '/api-info/web-socket-events',
        icon: `${ICONS}/web.svg`,
        keywords: ['socket', 'realtime', 'ws'],
    },
    {
        label: 'Initializers',
        section: EDashSection.BUILD,
        description: 'Setup code which runs when a sandbox starts.',
        route: '/api-info/process-initializers/main',
        icon: `${ICONS}/process_initializers.svg`,
        keywords: ['init', 'startup', 'bootstrap'],
    },
    {
        label: 'Utility Classes',
        section: EDashSection.BUILD,
        description: 'Code shared between all your APIs.',
        route: '/utility/utility-classes/utility-classes-internal/main',
        icon: `${ICONS}/utility.svg`,
        keywords: ['utils', 'helpers', 'classes'],
    },
    {
        label: 'API Testing',
        section: EDashSection.BUILD,
        description: 'Send a request to any API and see its response.',
        route: '/api-info/api-testing/testing',
        icon: `${ICONS}/testing.svg`,
        keywords: ['test', 'qa'],
    },
    {
        label: 'Test Cases',
        section: EDashSection.BUILD,
        // In the list row : five wide tiles + eight tiles fill the panel's three rows of six columns exactly.
        size: 'sm',
        description: 'Test cases with mocks for your code, with coverage.',
        route: '/api-info/test-cases/layout',
        icon: `${ICONS}/test-cases.svg`,
        keywords: ['test cases', 'unit tests', 'mock', 'mocks', 'coverage', 'npm run test', 'assert', 'custom api tests', 'utility class tests'],
    },
    {
        label: 'Generated Interfaces',
        section: EDashSection.BUILD,
        size: 'sm',
        description: 'Generated TypeScript interfaces, to read or download.',
        route: '/utility/ts-gen-interfaces/main',
        icon: `${ICONS}/typescript.svg`,
        keywords: ['typescript', 'interfaces', 'types', 'codegen'],
    },

    // ---- Security ----
    {
        label: 'APIs Security Report & Actions',
        section: EDashSection.SECURITY,
        size: 'lg',
        description: 'See who can read rows of others, and fix it.',
        route: '/permissions/security-report/layout',
        icon: `${ICONS}/security-report.svg`,
        keywords: ['security', 'report', 'audit', 'row scope', 'pre-hook', 'data leak', 'permissions', 'score', 'fix', 'actions'],
        badge: 'new',
    },
    {
        label: 'API Group Permissions',
        section: EDashSection.SECURITY,
        size: 'lg',
        description: 'What each group can read or write.',
        route: '/permissions/group/group-layout',
        icon: `${ICONS}/api-group.svg`,
        keywords: ['group', 'permissions', 'access'],
    },
    {
        label: 'API User Permissions',
        section: EDashSection.SECURITY,
        description: 'The API users and the groups they belong to.',
        route: '/permissions/api-user/layout',
        icon: `${ICONS}/api-user.svg`,
        keywords: ['user', 'permissions', 'access'],
    },
    {
        label: 'Auth Providers',
        section: EDashSection.SECURITY,
        description: 'How your users sign in and get their tokens.',
        route: '/permissions/auth-providers/layout',
        icon: `${ICONS}/db-token-generator.svg`,
        keywords: ['token', 'jwt', 'auth', 'provider', 'sso', 'sign in'],
    },
    {
        label: 'Secret Management',
        section: EDashSection.SECURITY,
        description: 'Keys and connection strings in encrypted secrets.',
        route: '/accounts/secret-management',
        icon: `${ICONS}/secret.svg`,
        keywords: ['secrets', 'vault', 'env'],
    },
    {
        label: 'Dev Account',
        section: EDashSection.SECURITY,
        size: 'sm',
        description: 'A workspace for every developer on this server.',
        route: '/accounts/dev-accounts',
        icon: `${ICONS}/dev.svg`,
        keywords: ['developer', 'account'],
        visible: (c) => c.userType === EUserType.ADMIN,
    },

    // ---- Database ----
    {
        label: 'ER Diagram',
        section: EDashSection.DATABASE,
        size: 'lg',
        description: 'Your tables and their relations in one diagram.',
        route: '/diagram/main',
        icon: `${ICONS}/diagram.svg`,
        keywords: ['entity', 'relationship', 'schema diagram'],
    },
    {
        label: 'Database Installer',
        section: EDashSection.DATABASE,
        description: 'MongoDB, PostgreSQL, MySQL or MariaDB in Docker on a server, with its instance, in one click.',
        route: '/utility/database-installer/main',
        icon: `${ICONS}/database-installer.svg`,
        badge: 'new',
        keywords: ['database installer', 'install database', 'new database', 'docker', 'container', 'mongodb', 'postgresql', 'postgres', 'mysql', 'mariadb', 'one click', 'create instance', 'launchpad'],
        visible: (c) => c.userType === EUserType.ADMIN || c.userType === EUserType.ROOT,
    },
    {
        label: 'Database Migration',
        section: EDashSection.DATABASE,
        description: 'Scripts which run once, in order, when a deployment brings them.',
        route: '/utility/system-migration/main',
        icon: `${ICONS}/db-m.svg`,
        keywords: ['migration', 'migrate', 'system migration'],
    },
    {
        label: 'Auto Increments',
        section: EDashSection.DATABASE,
        size: 'sm',
        description: 'The last generated value of every auto-increment field.',
        route: '/utility/auto-increment/main',
        icon: `${ICONS}/increment.svg`,
        keywords: ['sequence', 'counter', 'auto increment'],
    },

    // ---- Operations ----
    {
        label: 'Log Explorer',
        section: EDashSection.OPERATIONS,
        description: 'Search and filter every logged API call.',
        route: '/utility/log-table/main',
        icon: `${ICONS}/log.svg`,
        keywords: ['logs', 'log table', 'log explorer', 'search logs', 'errors', 'trace'],
    },
    {
        label: 'Servers',
        section: EDashSection.OPERATIONS,
        description: 'Every server of the installation : version, threads, sandboxes, machine and connections.',
        route: '/dashboard/summary-dashboard',
        icon: `${ICONS}/nodes.svg`,
        keywords: ['cluster', 'nodes', 'servers', 'server node configurations', 'threads', 'configurations'],
    },
    {
        label: 'Redis Dashboard',
        section: EDashSection.OPERATIONS,
        description: 'Browse the Redis keys, change their values and expiry.',
        route: '/dashboard/redis-dashboard',
        faIcon: 'fas fa-server',
        keywords: ['cache', 'redis'],
    },
    {
        label: 'Git Integration',
        section: EDashSection.OPERATIONS,
        description: 'Branches, commits, push and pull from the admin panel.',
        route: '/utility/git/main',
        icon: `${ICONS}/git-integration.svg`,
        keywords: ['git', 'branch', 'branches', 'commit', 'push', 'pull', 'status', 'diff', 'revert', 'repository', 'version control'],
    },
    {
        label: 'CI/CD Integration',
        short: 'CI/CD',
        section: EDashSection.OPERATIONS,
        description: 'Deployment hooks. Your Git host or your CI calls one to pull this project into the server.',
        route: '/utility/cicd',
        icon: `${ICONS}/cicd-deployment.svg`,
        keywords: ['ci', 'cd', 'ci/cd', 'cicd', 'deploy', 'deployment', 'deployment hooks', 'deploy hook', 'webhook', 'github', 'gitlab', 'bitbucket', 'gitea', 'azure devops', 'jenkins', 'continuous integration', 'continuous deployment', 'pull'],
        visible: (c) => c.userType === EUserType.ADMIN,
    },
    {
        label: 'Log Profile',
        section: EDashSection.OPERATIONS,
        size: 'sm',
        description: 'Choose what is logged.',
        route: '/utility/log-profile/main',
        icon: `${ICONS}/log-profile.svg`,
        keywords: ['logging', 'log profile'],
    },
    {
        label: 'Native Process Logs',
        section: EDashSection.OPERATIONS,
        size: 'sm',
        description: 'The process output of each server, to read or download.',
        route: '/utility/native-process-logs',
        icon: `${ICONS}/native-process-logs.svg`,
        keywords: ['process logs', 'native', 'stdout'],
    },
    {
        label: 'Sandbox Settings',
        section: EDashSection.OPERATIONS,
        size: 'sm',
        description: 'Where code runs : languages, packages, permissions, sandboxes.',
        route: '/utility/sandbox-settings/main',
        icon: `${ICONS}/sandbox.svg`,
        keywords: ['sandbox', 'settings', 'runtime', 'node.js', 'bun', 'deno', 'permissions', 'packages', 'dockerfile', 'edge functions', 'resources', 'memory limit', 'cpu limit', 'processors', 'runners', 'out of memory'],
    },
    {
        label: 'Upgrade/Downgrade Engine',
        short: 'Upgrade Engine',
        section: EDashSection.OPERATIONS,
        size: 'sm',
        description: 'Install another version : a bundle, npm, or a webhook your pipeline calls.',
        route: '/utility/deploy-api-maker',
        icon: `${ICONS}/api-maker-deployment.svg`,
        keywords: ['deploy', 'deployment', 'release', 'upgrade', 'downgrade', 'version', 'webhook', 'pipeline'],
    },

    // ---- Docs & Learning ----
    {
        label: 'Docs',
        section: EDashSection.RESOURCES,
        description: 'The documentation. Opens in a new tab.',
        href: 'https://docs.apimaker.dev/',
        icon: `${LOGOS}/logo_docs.svg`,
        faIcon: 'fas fa-book-open',
        keywords: ['documentation', 'docs', 'help'],
    },
    {
        label: 'Learn',
        section: EDashSection.RESOURCES,
        description: 'Video tutorials, by topic. Opens in a new tab.',
        href: 'https://apimaker.dev/videos',
        faIcon: 'fas fa-graduation-cap',
        keywords: ['tutorial', 'youtube', 'video', 'videos', 'course', 'learn'],
    },

];

/** Sections in display order (palette groups), with the icon of their heading. */
export const DASH_SECTIONS: IDashSection[] = [
    {
        key: EDashSection.BUILD,
        faIcon: 'fas fa-code',
    },
    {
        key: EDashSection.SECURITY,
        faIcon: 'fas fa-shield-alt',
    },
    {
        key: EDashSection.DATABASE,
        faIcon: 'fas fa-database',
    },
    {
        key: EDashSection.OPERATIONS,
        faIcon: 'fas fa-wave-square',
    },
    {
        key: EDashSection.RESOURCES,
        faIcon: 'fas fa-book-open',
    },
    {
        key: EDashSection.DEPRECATED,
        faIcon: 'fas fa-archive',
    },
];

export function isDeprecatedPage(page: IDashPage): boolean {
    return page.badgeType === 'deprecated';
}

/** The section a page is listed under : its own one, or "Deprecated Features" once it carries the deprecated badge. */
export function dashSectionOf(page: IDashPage): EDashSection {
    return isDeprecatedPage(page) ? EDashSection.DEPRECATED : page.section;
}

/** Name of the section a page is shown in, whose words find the page : the registry section unless told otherwise. */
export type TSectionName = (page: IDashPage) => string;

/**
 * Does this page match the search query? Every whitespace-separated token must be found (AND semantics) :
 * anywhere in the label or the keywords, or as a whole word of the section name
 * ("security" lists the Security pages, but "log" does not list all of "APIs & Logic").
 * `sectionOf` names the section the page is shown in (the ⌘K palette : the columns of the dashboard).
 */
export function matchesQuery(page: IDashPage, q: string, sectionOf: TSectionName = dashSectionOf): boolean {
    const needle = q.trim().toLowerCase();
    if (!needle) return true;
    const hay = [page.label, ...(page.keywords || [])].join(' ').toLowerCase();
    const sectionWords = sectionOf(page).toLowerCase().split(/[^a-z0-9]+/);
    return needle.split(/\s+/).every((tok) => hay.includes(tok) || sectionWords.includes(tok));
}

/**
 * How well a page answers the search query, best first : 0 its label is the query, 1 its label starts with it, 2 every
 * word of the query is in its label, 3 it is found through its keywords or its section ; -1 it does not match. Without
 * a query every page answers it.
 */
export function queryRank(page: IDashPage, q: string, sectionOf: TSectionName = dashSectionOf): number {
    const needle = q.trim().toLowerCase().replace(/\s+/g, ' ');
    if (!needle) return 0;
    if (!matchesQuery(page, q, sectionOf)) return -1;
    const label = page.label.toLowerCase();
    if (label === needle) return 0;
    if (label.startsWith(needle)) return 1;
    if (needle.split(' ').every((tok) => label.includes(tok))) return 2;
    return 3;
}

/**
 * The pages which match the query, the best answers first (queryRank) : "database migration" opens Database Migration,
 * not a page which only names migrations among its keywords. A deprecated page comes after the others ; pages which
 * answer as well keep their order.
 */
export function rankedMatches(pages: IDashPage[], q: string, sectionOf: TSectionName = dashSectionOf): IDashPage[] {
    return pages
        .map((page, at) => ({
            page,
            at,
            rank: queryRank(page, q, sectionOf),
        }))
        .filter((match) => match.rank >= 0)
        .sort((a, b) => Number(isDeprecatedPage(a.page)) - Number(isDeprecatedPage(b.page)) || a.rank - b.rank || a.at - b.at)
        .map((match) => match.page);
}

/** Pages visible for the given auth/settings context. */
export function visiblePages(ctx: IDashPageCtx): IDashPage[] {
    return DASH_PAGES.filter((p) => !p.visible || p.visible(ctx));
}

/** '/area/feature' of a URL : every page of the admin panel lives under its own first two path segments. */
export function routeHead(url: string): string {
    return url.split(/[?#]/)[0].split('/').filter(Boolean).slice(0, 2).join('/');
}

/** The page a URL belongs to, whatever view of that page is open ('/api-info/am-events/layout' is still "Events"). */
export function pageOfUrl(url: string, pages: IDashPage[]): IDashPage | undefined {
    const head = routeHead(url);
    return head ? pages.find((p) => !!p.route && routeHead(p.route) === head) : undefined;
}
