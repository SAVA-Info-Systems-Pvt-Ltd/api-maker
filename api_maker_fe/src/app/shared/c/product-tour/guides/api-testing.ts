import { ITourGuide } from '../tour-types';

export const API_TESTING: ITourGuide = {
    page: 'API Testing',
    route: '/api-info/api-testing',
    about: 'Send a request to any API and read its answer.',
    items: [
        {
            at: '[data-tour="api-send"]',
            title: 'SEND',
            say: 'Sends the request with the values above. The answer shows below.',
        },
        {
            at: '[data-test="response-tab"]',
            title: 'The answer',
            say: 'The answer of the call, its headers and how long it took.',
        },
    ],
};
