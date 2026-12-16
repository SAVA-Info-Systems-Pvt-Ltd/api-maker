import { ITourGuide } from '../tour-types';

export const SECURITY_REPORT: ITourGuide = {
    page: 'APIs Security Report & Actions',
    route: '/permissions/security-report',
    about: 'Who can read rows of others, and how to fix it.',
    items: [
        {
            at: '[data-tour="security-scan"]',
            title: 'Scan the account',
            say: 'Reads your groups, API users, auth providers, settings, hooks and code.',
        },
    ],
};
