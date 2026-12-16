import { ITourGuide } from '../tour-types';

export const GROUP_PERMISSIONS: ITourGuide = {
    page: 'API Group Permissions',
    route: '/permissions/group',
    about: 'What each group may read or write.',
    items: [
        {
            at: '[data-tour="group-add"]',
            title: 'Add a group',
            say: 'Choose the instances, tables and APIs its members may call.',
        },
    ],
};
