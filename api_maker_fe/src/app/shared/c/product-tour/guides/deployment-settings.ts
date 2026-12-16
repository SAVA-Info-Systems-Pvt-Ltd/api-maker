import { ITourGuide } from '../tour-types';

export const DEPLOYMENT_SETTINGS: ITourGuide = {
    page: 'Deployment Settings',
    route: '/root-settings/deployment-settings',
    about: 'Logs, Redis, tokens, secrets, sandboxes and limits of every server.',
    items: [
        {
            at: '[data-test="dep-save"]',
            title: 'Save',
            say: 'Saves the settings. Some need a restart : the page says which.',
        },
        {
            at: '[data-test="dep-export"]',
            title: 'Export',
            say: 'Saves the settings as a file, to copy an installation.',
        },
    ],
};
