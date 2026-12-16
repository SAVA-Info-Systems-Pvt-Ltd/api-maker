import { ITourGuide } from '../tour-types';

export const SYSTEM_API: ITourGuide = {
    page: 'System API',
    route: '/api-info/system-api',
    about: 'Ready APIs for encryption, hashing, Redis, tokens and events.',
    items: [
        {
            at: '.g-action',
            title: 'Test an API',
            say: 'Opens API Testing on this API.',
        },
    ],
};
