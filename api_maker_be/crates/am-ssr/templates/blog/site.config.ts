import { defineSite } from 'am-ssr';

/** The settings of the blog : values, read when this file is saved. */
export default defineSite({
    title: '__SITE_TITLE__',
    titleTemplate: '%s · __SITE_TITLE__',
    description: 'Notes on building websites, data and the web.',
    lang: 'en',
    // Posts from a table : list it here (see lib/posts.ts).
    data: { read: [] },
    // Pages which say nothing are kept a minute for anonymous visitors.
    cache: { maxAge: 60, staleWhileRevalidate: 300, scope: 'public', tags: ['posts'] },
    seo: { sitemap: true, robots: 'allow' },
    security: { csp: 'strict' },
    redirects: [{ from: '/feed', to: '/rss.xml', status: 301 }],
});
