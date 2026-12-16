import { defineSite } from 'am-ssr';

/** The settings of the docs : values, read when this file is saved. */
export default defineSite({
    title: '__SITE_TITLE__',
    titleTemplate: '%s · __SITE_TITLE__ docs',
    description: 'Everything about the product, from the first step to the last detail.',
    lang: 'en',
    // Docs change when they are saved : a save of the website drops the kept pages.
    cache: { maxAge: 3600, staleWhileRevalidate: 86400, scope: 'public' },
    security: { csp: 'strict' },
    seo: { sitemap: true, robots: 'allow' },
    redirects: [{ from: '/docs', to: '/docs/getting-started/introduction', status: 302 }],
});
