import { defineSite } from 'am-ssr';

/** The settings of the website : values, read when this file is saved. */
export default defineSite({
    title: '__SITE_TITLE__',
    titleTemplate: '%s · __SITE_TITLE__',
    lang: 'en',
    // The tables `ctx.db` reaches : 'instance/database/table'. Nothing until it is listed.
    data: { read: [], write: [] },
    security: { csp: 'strict' },
});
