import { defineSite } from 'am-ssr';

/** The settings of the product page : values, read when this file is saved. */
export default defineSite({
    title: '__SITE_TITLE__',
    titleTemplate: '%s · __SITE_TITLE__',
    description: 'Ship your next product in days, not months.',
    lang: 'en',
    data: {
        // The newsletter adds addresses : it never reads, changes nor removes one.
        write: [{ table: 'mongodb/marketing/subscribers', allow: ['create'] }],
    },
    // The pages are the same for everyone : kept 10 minutes by default.
    cache: { maxAge: 600, staleWhileRevalidate: 3600, scope: 'public' },
    security: { csp: 'strict' },
    seo: { sitemap: true, robots: 'allow' },
});
