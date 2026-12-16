import { ITourGuide } from '../tour-types';

export const WELCOME: ITourGuide = {
    page: 'Dashboard',
    route: '/dashboard/welcome',
    about: 'The map of the product : five columns, every page in its place.',
    items: [
        {
            at: '[data-tour="dash-search"]',
            title: 'Search',
            say: 'Finds a page by what it does. Press Enter to open it.',
        },
        {
            at: '[data-test="dash-tour"]',
            title: 'The tour',
            say: 'Starts the tour, or goes on from the step where you stopped.',
        },
    ],
};
