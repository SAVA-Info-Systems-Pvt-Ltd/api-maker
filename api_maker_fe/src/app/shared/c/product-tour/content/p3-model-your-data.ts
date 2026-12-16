import { ITourSection } from '../tour-types';
import { AUTO_INCREMENTS, DB_API, ER_DIAGRAM } from './pages';

export const P3: ITourSection = {
    id: 'p3',
    title: 'Model your data',
    sub: 'Rules, types and relations of your tables.',
    icon: 'fas fa-table',
    finish: 'Your data now has rules the server enforces on every call.',
    steps: [
        {
            id: 'schemas',
            title: 'Add rules with a schema',
            what: 'A schema says what a row must look like. The server refuses a bad row before it reaches your database.',
            doIt: ['Open the schema of {{table}}.', 'Add a required field. Save.', 'Send a row without it.', 'Read the refusal.'],
            route: DB_API,
            spots: [{
                // Add/Edit Schema : it shows once a table of the list is ticked.
                at: '[data-tour="table-schema"]',
                line: 0,
                open: 'Pick your instance and database, then tick the table in its list.',
            }],
            writes: true,
            lookOnly: 'This is your own table, so the tour does not change its schema. Open it and read how its fields are checked.',
            videos: ['table-schemas'],
            docs: ['v4/docs/schema/schema'],
        },
        {
            id: 'data-types',
            title: 'Use rich data types',
            what: 'A field can hold JSON, a vector, bytes or a shape. Every API reads and writes them for you.',
            doIt: ['Add a JSON or vector field in the designer.', 'Save a value.', 'Read it back.'],
            route: DB_API,
            writes: true,
            lookOnly: 'This is your own table, so the tour does not add a field. Watch the video to see each type.',
            videos: ['data-types'],
            docs: ['v4/docs/schema/data-types'],
        },
        {
            id: 'safe-fields',
            title: 'Protect sensitive fields',
            what: 'Mark a field as encrypted or hashed and the server handles it on every call. Counters give rows their running numbers.',
            doIt: ['Mark a field as encrypted or hashed.', 'Open Auto Increments.', 'Read the counters.'],
            route: AUTO_INCREMENTS,
            writes: true,
            lookOnly: 'This is your own table, so the tour does not change a field. Read the counters on this page.',
            videos: ['encryption-ids-and-locking'],
            docs: ['v4/docs/features/optimistic-concurrency-control', 'v4/docs/features/auto-increment'],
            covers: ['Auto Increments'],
        },
        {
            id: 'relations',
            title: 'See your relations',
            what: 'The ER Diagram draws your tables and how they link. It reads your schemas, so it never goes out of date.',
            doIt: ['Tick the tables you want to see.', 'Press the button to draw them.', 'Find one relation between two tables.'],
            route: ER_DIAGRAM,
            spots: [{
                at: '[data-tour="er-load"]',
                line: 1,
            }],
            tick: {
                kind: 'route',
                route: ER_DIAGRAM,
            },
            videos: ['relations-and-er-diagram'],
            docs: ['v4/docs/logs/logs-and-dashboards#er-diagram'],
            covers: ['ER Diagram'],
        },
    ],
};
