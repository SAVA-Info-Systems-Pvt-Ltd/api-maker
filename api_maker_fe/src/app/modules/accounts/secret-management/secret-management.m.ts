import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AdminG } from 'src/app/guards/admin.g';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { MonacoEditorModalM } from '../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.m';
import { SecManLayoutC } from './sec-man-layout/sec-man-layout.c';
import { SecManWC } from './secret-man-w/sec-man-w.c';

const routes = [
    {
        path: '',
        component: SecManLayoutC,
        canActivate: [AdminG],
    },
];

const components = [
    SecManLayoutC,
    SecManWC,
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
export class SecretManagementM {

}
