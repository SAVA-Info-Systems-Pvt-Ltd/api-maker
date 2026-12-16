import { defineSite } from 'am-ssr';

/** The settings of the shop : values, read when this file is saved. */
export default defineSite({
    title: '__SITE_TITLE__',
    titleTemplate: '%s · __SITE_TITLE__',
    description: 'Things for a calm home, made to last.',
    lang: 'en',

    // The customers sign in with the auth provider `customers` (a token generator of the account). A page which asks
    // for a signed-in visitor sends the others to /login?next=...
    auth: { providers: ['customers'], loginPath: '/login', sessionDays: 30 },

    data: {
        read: [
            // Every visitor reads the products : these columns only (what a product costs the shop stays in the table).
            {
                table: 'mongodb/shop/products',
                fields: ['_id', 'slug', 'name', 'price', 'category', 'icon', 'description', 'stock', 'featured', 'rating'],
            },
            // A customer reads its own orders, nobody else's.
            { table: 'mongodb/shop/orders', where: { customer_id: '$user._id' }, requireUser: true },
        ],
        write: [
            // A visitor signs up : it adds a customer, never changes nor removes one, and the customer is in the group
            // `customer` whatever the page sent.
            { table: 'mongodb/shop/customers', allow: ['create'], set: { groups: ['customer'] } },
            // A customer places orders : each gets the id of the customer, and none is changed afterwards.
            { table: 'mongodb/shop/orders', where: { customer_id: '$user._id' }, requireUser: true, allow: ['create'] },
        ],
    },

    security: { csp: 'strict' },
    seo: { sitemap: true, robots: 'allow' },
});
