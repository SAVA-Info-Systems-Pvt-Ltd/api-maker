import { ITourGuide } from '../tour-types';

export const SCHEDULERS: ITourGuide = {
    page: 'Schedulers',
    route: '/api-info/schedulers',
    about: 'Code on an interval or a cron line, with the logs of each run.',
    items: [
        {
            at: '[data-tour="scheduler-add"]',
            title: 'Add a scheduler',
            say: 'Set when it runs and on which servers.',
        },
    ],
};
