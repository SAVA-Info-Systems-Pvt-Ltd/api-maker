import { NgModule } from '@angular/core';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { ProcessInitializersFormC } from './process-initializers-form.c';
import { MonacoEditorModalM } from '../../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.m';

const components = [
    ProcessInitializersFormC,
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
export class ProcessInitializersFormM {

}
