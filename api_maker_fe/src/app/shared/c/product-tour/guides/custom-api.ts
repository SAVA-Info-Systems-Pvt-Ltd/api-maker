import { ITourGuide } from '../tour-types';

export const CUSTOM_API: ITourGuide = {
    page: 'Custom API',
    route: '/api-info/custom-api',
    about: 'Your own endpoints, each with its code, its settings and its numbers.',
    items: [
        {
            at: '[data-tour="custom-api-add"]',
            title: 'Add a custom API',
            say: 'Opens the editor with a working example.',
        },
    ],
};
