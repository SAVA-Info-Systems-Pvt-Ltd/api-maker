import { ITourSection } from '../tour-types';
import { SECRETS, WELCOME } from './pages';

export const P2: ITourSection = {
    id: 'p2',
    title: 'Know your panel',
    sub: 'Find any page in two keystrokes.',
    icon: 'fas fa-compass',
    finish: 'You can reach every page, and every control explains itself.',
    steps: [
        {
            id: 'dashboard-map',
            title: 'Read the dashboard',
            what: 'The dashboard is the map of the product : five columns, every page in its place. The menus of the top bar are the same five sections. The search box finds a page by what it does.',
            doIt: ['Type cron in the search box of the dashboard.', 'Press Enter.'],
            route: WELCOME,
            spots: [{
                at: '[data-tour="dash-search"]',
                line: 0,
            }],
            tick: {
                kind: 'route',
                route: '/api-info/schedulers',
            },
            videos: ['admin-panel-tour'],
            docs: ['v4/docs/getting-started/how-it-works'],
            // The account of a project moved from Supabase finds its section in the same map.
            covers: ['the five columns', 'the dashboard search', 'Supabase'],
        },
        {
            id: 'palette',
            title: 'Jump to any page',
            what: 'One shortcut opens a search over every page, wherever you are. You never need to walk the menus.',
            // A page every person sees.
            doIt: ['Press ⌘K or Ctrl K.', 'Type secret.', 'Press Enter.'],
            tick: {
                kind: 'route',
                route: SECRETS,
            },
            covers: ['the top menus', 'Search pages'],
        },
        {
            id: 'top-bar-tools',
            title: 'Use the top bar',
            what: 'The top bar has your tools on every page : live logs, system logs, docs and the theme.',
            doIt: ['Open Console Logs View and close it.', 'Open System Logs and close it.', 'Open Docs & Learning.', 'Switch the theme.'],
            spots: [
                {
                    at: '[data-tour="hdr-console"]',
                    line: 0,
                },
                {
                    at: '[data-tour="hdr-logs"]',
                    line: 1,
                },
                {
                    at: '[data-menu="help"]',
                    line: 2,
                },
                {
                    at: '.hdr-theme',
                    line: 3,
                },
            ],
            docs: ['v4/docs/features/developer-tools'],
            covers: ['Docs', 'Learn', 'Console Logs View', 'System Logs', 'Docs & Learning', 'Git Integration icon', 'Database migration icon', 'Local clients', 'Switch the theme', 'Product tour'],
        },
        {
            id: 'user-menu',
            title: 'Open your user menu',
            what: 'Your account lives behind your name : your details, your two-step sign-in, where you are signed in, how the panel looks and your sync token.',
            doIt: ['Open the user menu.', 'Read each entry.'],
            spots: [{
                at: '[data-menu="user"]',
                line: 0,
            }],
            covers: ['User Info', 'My Security', 'Active Sessions', 'Appearance', 'Local Client Sync Token', 'Restart All Process', 'Restart All Sandbox', 'Logout'],
        },
        {
            id: 'explain-page',
            title: 'Ask any page what it does',
            what: 'Every page can explain itself. Numbers appear on its controls and you walk them. Press the ? key on any page to start.',
            doIt: ['Press Explain below.', 'Walk the marks with the arrow keys.'],
            route: WELCOME,
            covers: ['Explain mode'],
        },
        {
            id: 'whole-product',
            title: 'See the whole product',
            what: 'Three videos show the whole product from far away, and one a real app which runs on it. Watch one when you have time.',
            doIt: ['Pick a video and watch it.'],
            videos: ['what-is-api-maker', 'trailer', 'full-demo', 'atomic-crm-on-api-maker'],
            docs: ['v4/docs/getting-started/how-it-works'],
        },
    ],
};
