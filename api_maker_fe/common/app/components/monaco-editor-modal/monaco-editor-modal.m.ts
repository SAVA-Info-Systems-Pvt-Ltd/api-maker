import { NgModule } from '@angular/core';
import { MonacoEditorModalC } from './monaco-editor-modal.c';
import { MonacoEditorM } from '../monaco-editor/monaco-editor.m';

const components = [MonacoEditorModalC];
const exports = [MonacoEditorModalC];

@NgModule({
    imports: [MonacoEditorM],
    declarations: [...components],
    exports: [...exports],
    providers: [],
})
export class MonacoEditorModalM {

}
