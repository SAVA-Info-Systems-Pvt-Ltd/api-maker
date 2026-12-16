import { NgModule } from '@angular/core';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { DatabasesMigrationFormC } from './databases-migration-form.c';
import { MonacoEditorModalM } from '../../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.m';

const components = [
    DatabasesMigrationFormC,
];

@NgModule({
    imports: [
        AppSharedM,
        MonacoEditorModalM,
    ],
    declarations: [...components],
    exports: [...components],
    providers: [],
})
export class DatabasesMigrationFormM {

}
