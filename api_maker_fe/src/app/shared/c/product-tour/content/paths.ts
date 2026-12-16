import { ITourPath } from '../tour-types';

/** Short lists of steps for one goal, across the sections : the tour is long, a goal is not. */
export const PANEL_PATHS: ITourPath[] = [
    {
        id: 'secure-api',
        title: 'Secure my API',
        sub: 'From open to locked down, in five steps.',
        icon: 'fas fa-lock',
        steps: ['users-groups', 'secrets', 'sign-in', 'roles', 'security-report'],
    },
    {
        id: 'own-code',
        title: 'Write my own code',
        sub: 'Custom logic, tested.',
        icon: 'fas fa-terminal',
        steps: ['first-custom-api', 'api-standards', 'hooks', 'shared-code', 'test-cases'],
    },
    {
        id: 'realtime',
        title: 'Go real time',
        sub: 'Events, live updates and schedules.',
        icon: 'fas fa-broadcast-tower',
        steps: ['events', 'websockets', 'schedulers', 'scheduler-locks'],
    },
    {
        id: 'website',
        title: 'Build a website',
        sub: 'Server rendered pages on your data.',
        icon: 'fas fa-globe',
        steps: ['ssr-first', 'ssr-data', 'ssr-cache', 'ssr-store'],
    },
    {
        id: 'team',
        title: 'Bring my team',
        sub: 'Git, editors and developer accounts.',
        icon: 'fas fa-user-friends',
        steps: ['git', 'developers', 'local-client', 'ai-assistants'],
    },
    {
        id: 'go-live',
        title: 'Go live',
        sub: 'What to check before real users arrive.',
        icon: 'fas fa-flag',
        steps: ['servers', 'logs', 'migrations', 'install-server', 'ship-to-production', 'cicd', 'upgrade-engine'],
    },
];
