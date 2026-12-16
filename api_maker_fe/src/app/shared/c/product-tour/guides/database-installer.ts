import { ITourGuide } from '../tour-types';

export const DATABASE_INSTALLER: ITourGuide = {
    page: 'Database Installer',
    route: '/utility/database-installer',
    about: 'MongoDB, PostgreSQL, MySQL or MariaDB in Docker on a server, with its instance, in one click.',
    items: [
        {
            at: '[data-test="dbi-engines"]',
            title: 'Pick a database',
            say: 'Everything is filled in : a free port, a random password and a first database.',
        },
        {
            at: '[data-test="dbi-install"]',
            title: 'Install a database',
            say: 'Choose its version, its server, and whether its instance is made too.',
        },
        {
            at: '[data-test="dbi-table"]',
            title: 'Your databases',
            say: 'Start, stop or restart one. Read its logs, copy its connection strings, or remove it.',
        },
    ],
};
