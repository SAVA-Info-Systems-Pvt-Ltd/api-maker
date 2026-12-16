import { NgModule } from '@angular/core';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { MonacoEditorModalM } from '../../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.m';
import { CustomTokenGeneratorFormC } from '../custom-token-generator-form/custom-token-generator-form.c';
import { DBTokenGeneratorFormC } from '../db-token-generator-form/db-token-generator-form.c';

const components = [
    DBTokenGeneratorFormC,
    CustomTokenGeneratorFormC,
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
export class TokenGeneratorFormM {
}
