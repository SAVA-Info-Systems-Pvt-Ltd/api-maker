import { ITourGuide } from '../tour-types';

export const SECRETS: ITourGuide = {
    page: 'Secret Management',
    route: '/accounts/secret-management',
    about: 'Keys and connection strings, encrypted. Your code reads them by name.',
    items: [
        {
            at: '[data-tour="secret-add"]',
            title: 'Add a secret',
            say: 'The Default secret holds what your instances read.',
        },
    ],
};
