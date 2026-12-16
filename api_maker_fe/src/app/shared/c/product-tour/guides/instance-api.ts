import { ITourGuide } from '../tour-types';

export const INSTANCE_API: ITourGuide = {
    page: 'Instance API (DB API)',
    route: '/api-info/db-cell',
    about: 'Your databases, their tables and every API of a table, from left to right.',
    items: [
        {
            at: '[data-tour="instance-add"]',
            title: 'Add an instance',
            say: 'An instance is one database server. Add one, then give it a connection string from a secret.',
        },
        {
            at: '[data-tour="database-add"]',
            title: 'Add a database',
            say: 'Makes a new database on the instance you selected.',
        },
        {
            at: '[data-tour="table-add"]',
            title: 'Add a table',
            say: 'Opens the Table Designer. The table gets every API at once.',
        },
        {
            at: '[data-tour="table-schema"]',
            title: 'Add or edit a schema',
            say: 'The rules of the table you ticked. The server checks every row against them.',
        },
        {
            at: '[data-test="db-more"]',
            title: 'More actions',
            say: 'Export, import and compact a database, or make schemas for its tables.',
        },
        {
            at: '[data-tour="db-bulk-schema"]',
            title: 'Bulk Schema Creation',
            say: 'Gives the tables you tick a schema read from what they hold. Their rows stay.',
        },
        {
            at: '[data-test="col-more"]',
            title: 'More actions of a table',
            say: 'Export or import a table, or write it as a script.',
        },
    ],
};
