import { ITourSection } from '../tour-types';
import { MIGRATIONS } from './pages';

export const P10: ITourSection = {
    id: 'p10',
    title: 'Data across environments',
    sub: 'Migrations, in order, on every server.',
    icon: 'fas fa-layer-group',
    finish: 'Your data moves between environments without surprises.',
    steps: [
        {
            id: 'migrations',
            title: 'Change databases safely',
            what: 'A migration script runs once, in order, on every server that deploys it. Changes you make here can record themselves.',
            doIt: ['Add a migration script.', 'Run it once.'],
            route: MIGRATIONS,
            spots: [{
                at: '[data-tour="migration-add"]',
                line: 0,
            }],
            videos: ['database-migrations'],
            docs: ['v4/docs/features/database-migration'],
            covers: ['Database Migration'],
        },
    ],
};
