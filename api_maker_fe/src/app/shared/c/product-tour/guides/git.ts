import { ITourGuide } from '../tour-types';

export const GIT: ITourGuide = {
    page: 'Git Integration',
    route: '/utility/git',
    about: 'Branches, commits, push and pull from the panel.',
    items: [
        {
            at: '[data-tour="git-settings"]',
            title: 'Git settings',
            say: 'The address of your repository and your branch.',
        },
        {
            at: '[data-tour="git-new-branch"]',
            title: 'New branch',
            say: 'Makes a branch from the one you choose.',
        },
        {
            at: '[data-tour="git-pull"]',
            title: 'Pull',
            say: 'Replaces the code of this account with the branch. This is how another server gets your work.',
        },
    ],
};
