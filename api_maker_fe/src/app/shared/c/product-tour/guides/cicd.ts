import { ITourGuide } from '../tour-types';

export const CICD: ITourGuide = {
    page: 'CI/CD Integration',
    route: '/utility/cicd',
    about: 'The deployment hooks of this project. Your Git host or your CI calls one, and the server pulls your branch.',
    items: [
        {
            at: '[data-test="cicd-repository"]',
            title: 'Repository',
            say: 'The repository every hook pulls : the one of the Git settings. The branch is the one a call pulls when it names none.',
        },
        {
            at: '[data-test="cicd-hook-add"]',
            title: 'New hook',
            say: 'An address with a token and a secret. Copy it to your Git host or to your CI.',
        },
        {
            at: '[data-test="cicd-hooks-table"]',
            title: 'Deployment hooks',
            say: 'Each hook, who may call it, and its address to copy. Edit one to see how each Git host calls it.',
        },
    ],
};
