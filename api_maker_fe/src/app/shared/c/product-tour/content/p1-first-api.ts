import { ITourSection } from '../tour-types';
import { DB_API, SECRETS, TABLE_CALL, testing } from './pages';

/** The small circle : from an empty account to a working API. */
export const P1: ITourSection = {
    id: 'p1',
    title: 'Your first API',
    sub: 'Seven small steps to a working API.',
    icon: 'fas fa-flag-checkered',
    finish: 'One table. Every API ready. No code.',
    finishVideo: 'how-api-maker-works',
    finishDocs: 'v4/docs/getting-started/how-it-works',
    steps: [
        {
            id: 'clean-start',
            title: 'Start clean, or keep the sample',
            what: 'New accounts come with a few sample items to learn from : custom APIs, a utility class, a WebSocket event and an auth provider. Keep them, or remove them in one click and start from nothing.',
            doIt: ['Read the list of sample items.', 'Press Keep the sample or Remove sample data.'],
            card: 'clean-start',
            tick: {
                kind: 'fact',
                fact: 'noSample',
            },
            videos: ['first-api-quick-start'],
            docs: ['v4/docs/getting-started/first-api'],
        },
        {
            id: 'connect-database',
            title: 'Connect a database',
            what: 'The server keeps connection strings in a secret, so they never sit in your code. Paste yours there, then check that the server can reach it.',
            doIt: ['Open the Default secret.', 'Paste your connection string at common.connectionString.mongodb. Save.', 'Open Instance API, select your instance and press Test Instance.'],
            route: SECRETS,
            spots: [{
                at: '[data-tour="instance-test"]',
                line: 2,
                open: 'Open Instance API, select your instance and press Edit.',
            }],
            tick: {
                kind: 'call',
                call: '/test-instance',
                method: 'POST',
                fact: 'ownInstance',
            },
            videos: ['connect-databases'],
            docs: ['v4/docs/apis-all/overview', 'v4/docs/Database-connection-string/mongodb-connection-strings'],
            covers: ['Instance API (DB API)', 'Database Installer'],
            noInstance: {
                what: 'The server keeps connection strings in a secret, so they never sit in your code. Each kind of database has its key there. Paste yours, then add an instance that uses it.',
                doIt: [
                    'Open the Default secret.',
                    'Paste your connection string at its key under common.connectionString. Save.',
                    'Open Instance API and press + above the list of instances.',
                    'Pick the database type, give it a name and pick the key you saved.',
                    'No database yet? Press New database in that dialog : the server installs one and makes the instance.',
                    'Press Save Instance. It tests the connection first.',
                ],
                spots: [
                    {
                        at: '[data-tour="instance-add"]',
                        line: 2,
                        open: 'Open Instance API from the dashboard.',
                    },
                    {
                        at: '[data-tour="instance-save"]',
                        line: 4,
                        open: 'Press + above the list of instances first.',
                    },
                ],
                // A test alone saves nothing : the step ticks once the instance is there.
                tick: {
                    kind: 'fact',
                    fact: 'ownInstance',
                },
            },
            onLaunchpad: {
                what: 'Launchpad runs your databases for you. It makes the instance here with one click, so there is nothing to paste.',
                doIt: ['Go back to Launchpad and open Databases.', 'Press Create instance on a database card.', 'Come back here. The instance is in the list.'],
                route: DB_API,
                spots: [{
                    at: '[data-tour="instance-add"]',
                    line: 2,
                    say: 'Your instances are listed here.',
                }],
            },
        },
        {
            // Right after the database answers : rows every later step can show, on the person's own database.
            id: 'tour-data',
            title: 'Add tour data',
            what: 'Fill your database with a small shop : customers, products and orders, made the way your kind of database works. Every next step has rows to show.',
            doIt: ['Read what the tour makes, and where.', 'Press Add tour data.'],
            card: 'tour-data',
            tick: {
                kind: 'fact',
                fact: 'tourData',
            },
            docs: ['v4/docs/getting-started/admin-panel#tour-data'],
            noInstance: {
                what: 'Tour data goes in a database of yours. Connect one in the step before, then come back here.',
                doIt: ['Do the step Connect a database first.', 'Come back here and press Add tour data.'],
            },
        },
        {
            id: 'make-table',
            title: 'Make a table',
            what: 'Design a table with the mouse, or give the tables your database has a schema in one go. The server gives each one every API at once.',
            doIt: ['Pick your instance and your database.', 'Press + above the list of tables.', 'Give it a name and add two fields.', 'Press Save.'],
            route: DB_API,
            spots: [
                {
                    at: '[data-tour="table-add"]',
                    line: 1,
                    open: 'Pick an instance and a database first : their lists are on the left.',
                },
                {
                    at: '[data-tour="table-name"]',
                    line: 2,
                    open: 'Press + above the list of tables first.',
                },
                {
                    at: '[data-tour="table-save"]',
                    line: 3,
                    open: 'The Save button is at the bottom of the designer.',
                },
            ],
            tick: {
                kind: 'fact',
                fact: 'anyTable',
            },
            // A database with tables already, a Launchpad sample among them : those tables get their schemas, and their rows stay.
            instead: {
                offer: 'Your database has tables already? Give them a schema in one go. Their rows stay.',
                button: 'Use my tables',
                back: 'Rather design a new table?',
                backButton: 'Design one',
                what: 'Each table you tick gets a schema read from what it holds, all in one go. Each one gets every API, and its rows stay as they are.',
                doIt: [
                    'Pick your instance, then tick your database in its list.',
                    'Open More Actions above the list of databases.',
                    'Press Bulk Schema Creation.',
                    'Tick your tables. Press Generate Schemas.',
                ],
                spots: [
                    {
                        at: '[data-test="db-more"]',
                        line: 1,
                        open: 'Pick your instance first : its databases come with it.',
                    },
                    {
                        at: '[data-tour="db-bulk-schema"]',
                        line: 2,
                        open: 'Tick your database first, then open More Actions.',
                    },
                    {
                        at: '[data-tour="bulk-schema-generate"]',
                        line: 3,
                        open: 'Press Bulk Schema Creation in More Actions first.',
                    },
                ],
            },
            videos: ['table-designer'],
            docs: ['v4/docs/schema/table-designer'],
        },
        {
            id: 'first-call',
            title: 'Make your first call',
            what: 'API Testing opens on the save API of {{table}}. Make a sample row, save it, then read it back with Get all. No code was written for these APIs.',
            doIt: [
                'Open the Body tab.',
                'Press Generate Data, then Single Object.',
                'Press SEND. The answer shows the row that was saved.',
                'Pick Get all in the list of APIs.',
                'Press SEND. Your row is in the answer.',
            ],
            // The table is the one the person just made : this step saves a sample row in it, on purpose. On a table
            // with rows of the person (not made in the tour) it opens on its other way, which only reads.
            route: testing('SCHEMA_POST_BULK_INSERT'),
            spots: [
                {
                    at: '.p-tabview-nav-link:has([data-tour="api-body-tab"])',
                    line: 0,
                    open: 'API Testing is still loading.',
                },
                {
                    at: '[data-tour="api-generate"]',
                    line: 1,
                    open: 'Pick Save single-multiple in the list of APIs, then open the Body tab.',
                },
                {
                    at: '[data-tour="api-send"]',
                    line: 2,
                    call: TABLE_CALL,
                    method: 'POST',
                },
                {
                    at: '[data-tour="api-pick"]',
                    line: 3,
                },
                {
                    at: '[data-tour="api-send"]',
                    line: 4,
                },
            ],
            tick: {
                kind: 'call',
                call: TABLE_CALL,
                method: 'GET',
                fromLine: 3,
            },
            // A table which holds the person's own rows (its schema read from it, or there from before) : it opens read only.
            instead: {
                offer: 'This table holds rows of your own? Only read them : nothing is written.',
                button: 'Only read',
                back: 'Your own rows : nothing is written. Want to save a sample row too?',
                backButton: 'Save one',
                ownRows: true,
                what: 'API Testing opens on the Get all API of {{table}}. Read its rows the way your app will. Nothing is written. No code was written for this API.',
                doIt: ['Press SEND.', 'Read your rows in the answer.'],
                route: testing('SCHEMA_GET_ALL'),
                spots: [{
                    at: '[data-tour="api-send"]',
                    line: 0,
                    open: 'API Testing is still loading.',
                }],
                tick: {
                    kind: 'call',
                    call: TABLE_CALL,
                    method: 'GET',
                },
            },
            videos: ['generated-apis-tour'],
            docs: ['v4/docs/apis-all/overview'],
            covers: ['API Testing'],
        },
        {
            // Before any call from outside : the token needs the password of the API user default, and a new account leaves it empty.
            id: 'api-password',
            title: 'Set the API password',
            what: 'Your app signs in as the API user "default". Its password is in your Default secret. A new account leaves it empty, so set it once.',
            doIt: [
                'Open the Default secret.',
                'Find common.apiUserPasswords.default. Type a password between the quotes.',
                'Press Save.',
            ],
            route: SECRETS,
            tick: {
                kind: 'fact',
                fact: 'apiPassword',
            },
            docs: ['v4/docs/secrets/secrets', 'v4/docs/apis-all/system-apis/system-generated-token-api'],
        },
        {
            id: 'call-from-outside',
            title: 'Call it from outside',
            what: 'Your app calls the same API from anywhere. Get a token, then read {{table}} from a terminal, or from Postman.',
            doIt: ['Copy the first line into a terminal. Put your password in it.', 'Put the token in the second line.', 'Copy the last line and read your rows.'],
            card: 'curl',
            videos: ['call-apis-from-your-app'],
            docs: ['v4/docs/apis-all/system-apis/system-generated-token-api'],
        },
    ],
};
