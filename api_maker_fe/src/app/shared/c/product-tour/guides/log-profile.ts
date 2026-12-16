import { ITourGuide } from '../tour-types';

export const LOG_PROFILE: ITourGuide = {
    page: 'Log Profile',
    route: '/utility/log-profile',
    about: 'Choose what is logged, so logs stay useful and small.',
    items: [
        {
            at: '[data-tour="log-profile-add"]',
            title: 'Add a profile',
            say: 'Pick the APIs and the parts of a call to keep.',
        },
    ],
};
