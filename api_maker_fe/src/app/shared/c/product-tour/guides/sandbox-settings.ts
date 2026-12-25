import { ITourGuide } from '../tour-types';

export const SANDBOX_SETTINGS: ITourGuide = {
    page: 'Sandbox Settings',
    route: '/utility/sandbox-settings',
    about: 'How your code runs : its runtime, its npm packages, its resources, its images and the allowed origins.',
    items: [
        {
            at: '[data-test="sb-tab-languages"]',
            title: 'Runtime & packages',
            say: 'Node.js, Bun or Deno, its version, and the npm packages your code gets.',
        },
        {
            at: '[data-test="sb-tab-resources"]',
            title: 'Resources',
            say: 'How much memory and CPU a sandbox can take.',
        },
        {
            at: '[data-test="sb-tab-images"]',
            title: 'Images',
            say: 'How many sandboxes run, and when they sleep.',
        },
        {
            at: '[data-test="sb-save"]',
            title: 'Save',
            say: 'Saves the settings. Sandboxes start again when they must.',
        },
    ],
};
