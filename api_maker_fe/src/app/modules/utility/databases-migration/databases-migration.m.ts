import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { AdminG } from '../../../guards/admin.g';
import { DatabasesMigrationLayoutC } from './databases-migration-layout/databases-migration-layout.c';
import { DatabasesMigrationListC } from './databases-migration-list/databases-migration-list.c';
import { DatabasesMigrationFormM } from './databases-migration-form/databases-migration-form.m';
import { RecordedChangesC } from './recorded-changes/recorded-changes.c';

const routes = [
    {
        path: 'main',
        component: DatabasesMigrationLayoutC,
        canActivate: [AdminG],
    },
];

const components = [
    DatabasesMigrationLayoutC,
    DatabasesMigrationListC,

];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
        DatabasesMigrationFormM,
        RecordedChangesC, // Standalone : the changes the panel recorded into a script, and what became of each here.
    ],
    declarations: [...components],
    exports: [...components],
    providers: [],
})
export class DatabasesMigrationM {

}
