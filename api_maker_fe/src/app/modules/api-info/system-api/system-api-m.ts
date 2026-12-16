import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { SystemApiLayoutC } from './system-api-layout/system-api-layout.c';
import { AdminG } from 'src/app/guards/admin.g';
import { SystemApiWC } from './system-api-w/system-api-w.c';
import { SystemApiFormC } from './system-api-w/system-api-form/system-api-form.c';
import { MonacoEditorModalM } from '../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.m';

const routes = [
    {
        path: 'layout',
        component: SystemApiLayoutC,
        canActivate: [AdminG],
    },
];

const components = [
    SystemApiLayoutC,
    SystemApiFormC,
    SystemApiWC,
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
        MonacoEditorModalM,
    ],
    declarations: [...components],
    exports: [...components],
    providers: [],
})
export class SystemApiM {

}
