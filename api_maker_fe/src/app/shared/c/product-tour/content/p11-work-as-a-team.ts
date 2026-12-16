import { ITourSection } from '../tour-types';
import { DEVELOPERS, GIT, REDIS } from './pages';

export const P11: ITourSection = {
    id: 'p11',
    title: 'Work as a team',
    sub: 'Your editor, your assistant, your repository.',
    icon: 'fas fa-users',
    finish: 'Your team works in its own editors, and git holds the history.',
    steps: [
        {
            id: 'local-client',
            title: 'Code in your own editor',
            what: 'The local client syncs your code both ways with your editor. Save a file and it runs on the server.',
            doIt: ['Make a sync token in your user menu.', 'Connect your editor.'],
            spots: [{
                at: '[data-menu="user"]',
                line: 0,
            }],
            tick: {
                kind: 'fact',
                fact: 'localClient',
            },
            videos: ['vs-code-local-client'],
            docs: ['v4/docs/getting-started/local-run'],
        },
        {
            id: 'ai-assistants',
            title: 'Bring your AI assistant',
            what: 'Every commit carries a guide for assistants. Yours writes code that fits this server from the first try.',
            doIt: ['Read what your assistant gets from AGENTS.md.'],
            videos: ['ai-assistants'],
            docs: ['v4/docs/ai/llms'],
        },
        {
            id: 'git',
            title: 'Connect a repository',
            what: 'Every item of your account can live in git. Commit, pull and review from the panel.',
            doIt: ['Open the settings of git.', 'Connect a repository.', 'Commit from the Git page.'],
            route: GIT,
            spots: [{
                at: '[data-tour="git-settings"]',
                line: 0,
            }],
            tick: {
                kind: 'fact',
                fact: 'gitConnected',
            },
            videos: ['git-integration'],
            docs: ['v4/docs/Git/git'],
            covers: ['Git Integration'],
        },
        {
            id: 'developers',
            title: 'Add a developer',
            what: 'Each developer gets a workspace of their own on this server, so nobody breaks the work of others.',
            doIt: ['Press Add New.', 'Fill in the form. Save.'],
            route: DEVELOPERS,
            spots: [{
                at: '[data-tour="developer-add"]',
                line: 0,
            }],
            tick: {
                kind: 'fact',
                fact: 'developer',
            },
            videos: ['developer-accounts'],
            docs: ['v4/docs/features/team-work#developer-accounts'],
            covers: ['Dev Account'],
        },
        {
            id: 'developer-tools',
            title: 'Use the developer tools',
            what: 'A Redis browser and ready TypeScript types for your app.',
            doIt: ['Open Redis Dashboard.', 'Open Generated Interfaces.'],
            route: REDIS,
            videos: ['developer-tools'],
            docs: ['v4/docs/features/developer-tools'],
            covers: ['Redis Dashboard', 'Generated Interfaces'],
        },
    ],
};
