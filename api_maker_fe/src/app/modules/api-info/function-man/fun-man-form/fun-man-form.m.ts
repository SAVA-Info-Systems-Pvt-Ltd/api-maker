import { NgModule } from '@angular/core';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { MonacoEditorModalM } from '../../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.m';
import { FunManFormC } from './fun-man-form.c';

const components = [
    FunManFormC,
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
export class FunManFormM {

}
