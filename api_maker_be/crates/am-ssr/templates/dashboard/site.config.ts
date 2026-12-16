import { defineSite } from 'am-ssr';

/** The settings of the app : values, read when this file is saved. */
export default defineSite({
    title: '__SITE_TITLE__',
    titleTemplate: '%s · __SITE_TITLE__',
    description: 'The support desk of the team.',
    lang: 'en',

    // The team signs in with the auth provider `staff`.
    auth: { providers: ['staff'], loginPath: '/login', sessionDays: 1 },
    // Every page is for signed-in people, but the pages which say `access: 'public'` (the sign-in).
    defaultAccess: 'authenticated',

    data: {
        read: ['mongodb/helpdesk/tickets'],
        write: [
            // The team creates and changes tickets. Removing one is for the group admin : the page checks it, and
            // `allow` keeps any other page of the website from removing rows by mistake.
            { table: 'mongodb/helpdesk/tickets', requireUser: true, allow: ['create', 'update', 'delete'] },
        ],
    },

    // An app of a team is no page for search engines.
    seo: { sitemap: false, robots: 'disallow', noIndex: true },
    security: { csp: 'strict', frameAncestors: ["'none'"] },
});
