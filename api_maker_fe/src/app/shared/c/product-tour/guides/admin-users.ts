import { ITourGuide } from '../tour-types';

export const ADMIN_USERS: ITourGuide = {
    page: 'Admin Users',
    route: '/accounts/admin-users',
    about: 'The admin accounts of this server and their API paths.',
    items: [
        {
            at: '[data-tour="admin-add"]',
            title: 'Add an admin',
            say: 'Each admin gets an account of its own.',
        },
    ],
};
