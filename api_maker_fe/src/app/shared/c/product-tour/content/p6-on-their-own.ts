import { ITourSection } from '../tour-types';
import { EVENTS, SCHEDULERS, WEBSOCKETS } from './pages';

export const P6: ITourSection = {
    id: 'p6',
    title: 'Things that run on their own',
    sub: 'Events, WebSockets and schedulers.',
    icon: 'fas fa-robot',
    finish: 'Your backend now acts by itself, on every server.',
    steps: [
        {
            id: 'events',
            title: 'React to a save',
            what: 'An event runs your code after an API call. Nothing has to wait for it, and the caller gets its answer at once.',
            doIt: ['Add an event.', 'Add a listener on a save.', 'Save a row and watch it trigger.'],
            route: EVENTS,
            spots: [{
                at: '[data-tour="event-add"]',
                line: 0,
            }, {
                at: '[data-tour="listener-add"]',
                line: 1,
                open: 'Pick an event first.',
            }],
            tick: {
                kind: 'fact',
                fact: 'ownEvent',
            },
            videos: ['events'],
            docs: ['v4/docs/apis-all/events/user-created-events-api'],
            covers: ['Events'],
        },
        {
            id: 'websockets',
            title: 'Push live updates',
            what: 'A WebSocket event pushes a message to every app that listens. Your code decides who may connect.',
            doIt: ['Add a WebSocket event.', 'Send a message to it from code.'],
            route: WEBSOCKETS,
            spots: [{
                at: '[data-tour="websocket-add"]',
                line: 0,
            }],
            tick: {
                kind: 'fact',
                fact: 'ownWebSocketEvent',
            },
            videos: ['websockets'],
            docs: ['v4/docs/pages/web-socket-event-page'],
            covers: ['WebSockets'],
        },
        {
            id: 'schedulers',
            title: 'Run code on a schedule',
            what: 'A scheduler runs your code on an interval or a cron line. Each run keeps its logs for you to read.',
            doIt: ['Add a scheduler.', 'Press Run now.', 'Read the run.'],
            route: SCHEDULERS,
            spots: [{
                at: '[data-tour="scheduler-add"]',
                line: 0,
            }],
            tick: {
                kind: 'fact',
                fact: 'anyScheduler',
            },
            videos: ['schedulers'],
            docs: ['v4/docs/apis-all/schedulers/user-created-schedulers-api'],
            covers: ['Schedulers'],
        },
        {
            id: 'scheduler-locks',
            title: 'Run once, or on every server',
            what: 'A scheduler can run on one server or on all of them. A lock keeps two runs from doing the same work.',
            doIt: ['Open a scheduler.', 'Set it to run on every server.', 'Read what a lock does.'],
            route: SCHEDULERS,
            videos: ['schedulers-every-server-and-locks'],
            docs: ['v4/docs/features/locks'],
        },
    ],
};
