import { ITourSection } from '../tour-types';
import { CUSTOM_API, DB_API, SYSTEM_API, UTILITY_CLASSES } from './pages';

const ADD = [{
    at: '[data-tour="custom-api-add"]',
    line: 0,
}];

export const P5: ITourSection = {
    id: 'p5',
    title: 'Your own code',
    sub: 'Custom APIs, hooks and shared code.',
    icon: 'fas fa-code',
    finish: 'When a generated API is not enough, your own code runs next to your data.',
    steps: [
        {
            id: 'first-custom-api',
            title: 'Write a custom API',
            what: 'A custom API is your own endpoint, in JavaScript or TypeScript, with your databases at hand. The server runs it in a sandbox.',
            doIt: ['Press Add New.', 'Write code that returns a greeting. Save.', 'Run it from API Testing.'],
            route: CUSTOM_API,
            spots: ADD,
            tick: {
                kind: 'fact',
                fact: 'ownCustomApi',
            },
            videos: ['first-custom-api'],
            docs: ['v4/docs/apis-all/custom-apis/user-created-custom-api'],
            covers: ['Custom API'],
        },
        {
            id: 'api-standards',
            title: 'Check what comes in',
            what: 'Give a custom API a schema for its query or body. Bad calls are refused with the standard error, before your code runs.',
            doIt: ['Add a query parameter schema.', 'Send a bad value.', 'Read the standard error.'],
            route: CUSTOM_API,
            videos: ['custom-api-standards'],
            docs: ['v4/docs/apis-all/error-codes'],
        },
        {
            id: 'api-gems',
            title: 'Use packages and uploads',
            what: 'Custom APIs can take files, cache answers and use any npm package. The samples show how.',
            doIt: ['Read a sample upload or cache API.', 'Add an npm package in Sandbox Settings.'],
            route: CUSTOM_API,
            videos: ['custom-api-gems'],
            docs: ['v4/docs/settings/customApiSettings'],
        },
        {
            id: 'hooks',
            title: 'Run code before an API',
            what: 'A hook runs your code before or after a generated API. Use it to check a call, or to change what it answers.',
            doIt: ['Open the APIs of {{table}}.', 'Add a pre hook.', 'Send a call and watch it run.'],
            route: DB_API,
            spots: [{
                at: '[data-tour="hook-add"]',
                line: 1,
                open: 'Open the hooks of an API first : its count is in the list of APIs.',
            }],
            tick: {
                kind: 'fact',
                fact: 'ownHook',
            },
            writes: true,
            lookOnly: 'This is your own table, so the tour adds no hook to it. Read how hooks run in the video.',
            videos: ['api-hooks'],
            docs: ['v4/docs/apis-all/hooks/preHook-api'],
        },
        {
            id: 'system-apis',
            title: 'Use the ready system APIs',
            what: 'Encryption, hashing, Redis, tokens and events are ready as APIs. Call them from outside, or from your own code.',
            doIt: ['Open System API.', 'Find Hash data.', 'Run it from API Testing.'],
            route: SYSTEM_API,
            videos: ['system-apis'],
            docs: ['v4/examples/sys/system/system'],
            covers: ['System API'],
        },
        {
            id: 'shared-code',
            title: 'Share code between APIs',
            what: 'A utility class is code every API can use. Initializers run once when a sandbox starts.',
            doIt: ['Add a utility class.', 'Call it from a custom API.', 'Open Initializers.'],
            route: UTILITY_CLASSES,
            tick: {
                kind: 'fact',
                fact: 'ownUtilityClass',
            },
            videos: ['utility-classes-and-initializers'],
            docs: ['v4/docs/utility-class/utility-class', 'v4/docs/features/process-initializers'],
            covers: ['Utility Classes', 'Initializers'],
        },
    ],
};
