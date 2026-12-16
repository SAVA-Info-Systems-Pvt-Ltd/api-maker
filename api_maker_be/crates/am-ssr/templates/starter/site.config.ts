import { defineSite } from 'am-ssr';

/**
 * The settings of the website. They are values : the server reads them when this file is saved, and decides with
 * them before any code of a page runs (who may open a page, what `ctx.db` reaches, the CSP, the cache).
 */
export default defineSite({
    title: '__SITE_TITLE__',
    // The title of a page goes in place of `%s`.
    titleTemplate: '%s · __SITE_TITLE__',
    description: 'A website written in TSX and rendered by the server.',
    lang: 'en',

    // The domains a reverse proxy serves the website at : for their requests, addresses are written without
    // `/ssr/__ACCOUNT_PATH__/__SITE_NAME__`.
    domains: [],

    // The tables `ctx.db` reaches. Nothing is reached until it is listed : `instance/database/table`.
    data: {
        read: [
            // The contacts of /examples/database : every visitor reads them (lib/contacts.ts names the same table).
            'mongodb/starter/contacts',
            // A table whose rows belong to visitors : each reaches its own.
            // { table: 'mongodb/shop/orders', where: { customer_id: '$user._id' }, requireUser: true },
        ],
        write: [
            // /examples/database/new : a signed-in visitor adds contacts, and never changes nor removes one. Every row
            // saved gets the id of the visitor in `createdBy`, whatever the form sent.
            { table: 'mongodb/starter/contacts', requireUser: true, allow: ['create'], set: { createdBy: '$user._id' } },
        ],
        // The hosts `ctx.fetch` may call.
        fetch: [],
    },

    // The auth providers (token generators) of the account the visitors sign in with : /examples/login signs in with
    // `customers`. A page which asks for a signed-in visitor sends the others to `loginPath`, with `?next=`.
    auth: { providers: ['customers'], loginPath: '/examples/login', sessionDays: 7 },

    // Who may open a page which says nothing : 'public', 'authenticated' or { groups: ['admin'] }.
    defaultAccess: 'public',

    security: {
        // `strict` : the scripts of the website, of its libraries, and the ones with the nonce of the page.
        csp: 'strict',
    },

    seo: { sitemap: true, robots: 'allow' },

    redirects: [{ from: '/home', to: '/', status: 301 }],
});
