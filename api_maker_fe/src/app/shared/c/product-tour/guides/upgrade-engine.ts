import { ITourGuide } from '../tour-types';

export const UPGRADE_ENGINE: ITourGuide = {
    page: 'Upgrade/Downgrade Engine',
    route: '/utility/deploy-api-maker',
    about: 'Install another version on every server.',
    items: [
        {
            at: '[data-tour="engine-deploy"]',
            title: 'Install',
            say: 'Installs the version you chose, server by server.',
        },
        {
            at: '[data-test="engine-hook-add"]',
            title: 'New webhook',
            say: 'An address your pipeline calls to install a version.',
        },
    ],
};
