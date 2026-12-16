import { ITourGuideItem } from '../tour-types';

/** The controls of the top bar : on every page, so Explain mode says them on every page. */
export const TOP_BAR: ITourGuideItem[] = [
    {
        at: '[data-tour="hdr-home"]',
        title: 'Dashboard',
        say: 'Goes back to the dashboard : the map of every page.',
    },
    {
        at: '.hdr-search',
        title: 'Search pages',
        say: 'Finds any page by what it does. ⌘K or Ctrl K opens it from any page.',
    },
    {
        at: '[data-menu="clients"]',
        title: 'Local clients',
        say: 'The developers who sync this account from their editors right now. Open it to see who they are.',
    },
    {
        at: '[data-tour="hdr-console"]',
        title: 'Console Logs View',
        say: 'What your own code printed. It can refresh by itself every few seconds.',
    },
    {
        at: '[data-tour="hdr-logs"]',
        title: 'System Logs',
        say: 'The logs of the API Maker server itself.',
    },
    {
        at: '[data-tour="hdr-git"]',
        title: 'Git Integration',
        say: 'Branches, commits, push and pull of your repository.',
    },
    {
        at: '[data-menu="help"]',
        title: 'Docs & Learning',
        say: 'The docs, the videos and the other places to learn API Maker.',
    },
    {
        at: '[data-test="hdr-tour"]',
        title: 'Product tour',
        say: 'Short steps from your first API to production. The ring around it shows how far you are.',
    },
    {
        at: '.hdr-theme',
        title: 'Light or dark',
        say: 'Switches the panel between light mode and dark mode. Appearance, in your user menu, has more : colours, font and text size.',
    },
    {
        at: '[data-menu="user"]',
        title: 'Your account',
        say: 'Your two-step sign-in, how the panel looks and Logout. Admins also find their details, the sync token and the restarts here.',
    },
];
