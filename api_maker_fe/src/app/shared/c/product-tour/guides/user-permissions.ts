import { ITourGuide } from '../tour-types';

export const USER_PERMISSIONS: ITourGuide = {
    page: 'API User Permissions',
    route: '/permissions/api-user',
    about: 'The API users and the groups they belong to.',
    items: [
        {
            at: '[data-tour="api-user-add"]',
            title: 'Add an API user',
            say: 'An API user signs in with its password and gets a token.',
        },
    ],
};
