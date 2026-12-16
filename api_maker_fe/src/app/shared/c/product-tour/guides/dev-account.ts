import { ITourGuide } from '../tour-types';

export const DEV_ACCOUNT: ITourGuide = {
    page: 'Dev Account',
    route: '/accounts/dev-accounts',
    about: 'A workspace for every developer on this server.',
    items: [
        {
            at: '[data-tour="developer-add"]',
            title: 'Add a developer',
            say: 'Each developer gets an account and an API path of its own.',
        },
    ],
};
