import { CommonModule } from '@angular/common';
import { NgModule } from '@angular/core';
import { MonacoEditorC } from './monaco-editor.c';

const components = [MonacoEditorC];
const exports = [MonacoEditorC];

@NgModule({
    imports: [CommonModule],
    declarations: [...components],
    exports: [...exports],
    providers: [],
})
export class MonacoEditorM {

}
