import { ITourGuide } from '../tour-types';

export const LOG_EXPLORER: ITourGuide = {
    page: 'Log Explorer',
    route: '/utility/log-table',
    about: 'Every logged API call, with its request, answer and timings.',
    items: [
        {
            at: '[data-tour="logs-search"]',
            title: 'Search',
            say: 'Runs the filter above on the time range you chose.',
        },
        {
            at: '[data-tour="logs-live"]',
            title: 'Live tail',
            say: 'Shows calls as they arrive.',
        },
    ],
};
