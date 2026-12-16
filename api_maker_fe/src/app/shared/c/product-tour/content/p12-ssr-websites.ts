import { ITourSection } from '../tour-types';
import { SSR } from './pages';

export const P12: ITourSection = {
    id: 'p12',
    title: 'SSR websites',
    sub: 'Websites next to your data.',
    icon: 'fas fa-window-maximize',
    finish: 'Your website renders on the server, next to your data.',
    steps: [
        {
            id: 'ssr-first',
            title: 'Make a website',
            what: 'Pick a template and the server renders your pages in TSX, next to your data. No second server is needed.',
            doIt: ['Press New website.', 'Pick a template.', 'Open it.'],
            route: SSR,
            spots: [{
                at: '[data-test="ssr-new-website"]',
                line: 0,
            }],
            tick: {
                kind: 'fact',
                fact: 'website',
            },
            videos: ['ssr-first-steps'],
            docs: ['v4/docs/ssr/index'],
            covers: ['SSR Websites'],
        },
        {
            id: 'ssr-data',
            title: 'Load data and take forms',
            what: 'A page loads its data on the server. A form sends back to it, and sign-in works out of the box.',
            doIt: ['Add a loader to a page.', 'Add a form.'],
            route: SSR,
            videos: ['ssr-data-forms-and-sign-in'],
            docs: ['v4/docs/ssr/data'],
        },
        {
            id: 'ssr-cache',
            title: 'Cache pages and help search engines',
            what: 'Turn on the page cache for speed. The SEO settings give each page its title and sitemap entry.',
            doIt: ['Turn on the page cache.', 'Read the SEO settings.'],
            route: SSR,
            videos: ['ssr-cache-and-seo'],
            docs: ['v4/docs/ssr/caching'],
        },
        {
            id: 'ssr-store',
            title: 'Read the store example',
            what: 'A small shop shows pages, a cart and sign-in working together.',
            doIt: ['Read the store example.'],
            videos: ['ssr-storefront'],
            docs: ['v4/docs/ssr/examples'],
        },
    ],
};
