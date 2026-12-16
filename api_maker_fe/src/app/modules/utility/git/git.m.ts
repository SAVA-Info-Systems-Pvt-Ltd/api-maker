import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AdminG } from 'src/app/guards/admin.g';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { MonacoEditorModalM } from '../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.m';
import { GitPageC } from './git-page/git-page.c';
import { GitPullPanelC } from './git-pull-panel/git-pull-panel.c';

const routes = [
    {
        path: 'main',
        component: GitPageC,
        canActivate: [AdminG],
    },
];

const components = [
    GitPageC,
    GitPullPanelC,
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
        MonacoEditorModalM,
    ],
    declarations: [...components],
    exports: [...components],
})
export class GitM {
}
