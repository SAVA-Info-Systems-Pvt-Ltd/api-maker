import { ITourGuide } from '../tour-types';

export const EVENTS: ITourGuide = {
    page: 'Events',
    route: '/api-info/am-events',
    about: 'An event runs your listeners after API calls, or when your own code triggers it.',
    items: [
        {
            at: '[data-tour="event-add"]',
            title: 'Add an event',
            say: 'Name it and choose what triggers it.',
        },
        {
            at: '[data-tour="listener-add"]',
            title: 'Add a listener',
            say: 'Your code which runs when the event fires. Pick an event first.',
        },
    ],
};
