import { ITourGuide } from '../tour-types';

export const INITIALIZERS: ITourGuide = {
    page: 'Initializers',
    route: '/api-info/process-initializers',
    about: 'Setup code which runs once when a sandbox starts.',
    items: [
        {
            at: '[data-tour="initializer-add"]',
            title: 'Add an initializer',
            say: 'Use it to open a connection, or to warm a cache.',
        },
    ],
};
