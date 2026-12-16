import { ITourSection } from '../tour-types';

/** The root user sees this section alone. It reuses two videos of P13, whose steps root does not see. */
export const R1: ITourSection = {
    id: 'r1',
    title: 'Run the installation',
    sub: 'Your servers, your admins, your settings.',
    icon: 'fas fa-crown',
    root: true,
    finish: 'You know what runs here, and who can use it.',
    steps: [
        {
            id: 'root-dashboard',
            title: 'Read your dashboard',
            what: 'The dashboard shows the server of this installation.',
            doIt: ['Open the dashboard.', 'Read the server.'],
            route: '/dashboard/root',
            tick: {
                kind: 'route',
                route: '/dashboard/root',
            },
            videos: ['root-and-admin-accounts'],
            docs: ['v4/docs/am-resources/api-maker-configurations'],
            covers: ['/dashboard/root', '/dashboard/root-nodes'],
        },
        {
            id: 'admin-users',
            title: 'Add an admin',
            what: 'Each admin gets an account with its own API path. The sample data checkbox decides if it starts with the small shop.',
            doIt: ['Press Add New.', 'Read the sample data checkbox.', 'Save the admin.'],
            route: '/accounts/admin-users',
            spots: [{
                at: '[data-tour="admin-add"]',
                line: 0,
            }],
            videos: ['management-api'],
            docs: ['v4/docs/am-resources/operate-api-maker-using-api'],
            covers: ['/accounts/admin-users'],
        },
        {
            id: 'deployment-settings',
            title: 'Read the server settings',
            what: 'Logs, Redis, tokens, secrets and limits of every server live here. Export them to copy an installation.',
            doIt: ['Read the settings of every server.'],
            route: '/root-settings/deployment-settings',
            spots: [{
                at: '[data-test="dep-export"]',
                line: 0,
            }],
            docs: ['v4/docs/am-resources/api-maker-configurations'],
            covers: ['/root-settings/deployment-settings'],
        },
        {
            id: 'security-settings',
            title: 'Set up sign-in rules',
            what: 'Two-step login is set here, for every account.',
            doIt: ['Read two-step login.'],
            route: '/root-settings/security-settings',
            docs: ['v4/docs/features/security-features'],
            covers: ['/root-settings/security-settings'],
        },
    ],
};
