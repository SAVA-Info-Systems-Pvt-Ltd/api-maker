import { ITourGuide } from '../tour-types';

export const SSR_WEBSITES: ITourGuide = {
    page: 'SSR Websites',
    route: '/ssr-websites',
    about: 'Your websites, rendered by the server next to your data.',
    items: [
        {
            at: '[data-test="ssr-new-website"]',
            title: 'New website',
            say: 'Pick a template. You get pages, a layout and a preview.',
        },
    ],
};
