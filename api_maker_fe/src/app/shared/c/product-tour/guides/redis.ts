import { ITourGuide } from '../tour-types';

export const REDIS: ITourGuide = {
    page: 'Redis Dashboard',
    route: '/dashboard/redis-dashboard',
    about: 'Browse the Redis keys, change their values and expiry.',
    items: [
        {
            at: '[data-tour="redis-add"]',
            title: 'Add a key',
            say: 'Writes a new key into Redis.',
        },
    ],
};
