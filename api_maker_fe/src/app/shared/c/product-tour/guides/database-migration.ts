import { ITourGuide } from '../tour-types';

export const DATABASE_MIGRATION: ITourGuide = {
    page: 'Database Migration',
    route: '/utility/system-migration',
    about: 'Scripts which run once, in order, on every server which deploys them.',
    items: [
        {
            at: '[data-tour="migration-add"]',
            title: 'Add a script',
            say: 'Write what it changes. It runs once per server.',
        },
    ],
};
