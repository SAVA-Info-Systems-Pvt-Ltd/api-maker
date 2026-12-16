import { ITourGuide } from '../tour-types';

export const WEBSOCKETS: ITourGuide = {
    page: 'WebSockets',
    route: '/api-info/web-socket-events',
    about: 'Live messages your apps receive. Your code decides who may connect.',
    items: [
        {
            at: '[data-tour="websocket-add"]',
            title: 'Add a WebSocket event',
            say: 'Name it and write who may connect.',
        },
    ],
};
