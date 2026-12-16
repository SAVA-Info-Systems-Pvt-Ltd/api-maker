import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AdminG } from 'src/app/guards/admin.g';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { MonacoEditorModalM } from '../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.m';
import { CoverageViewerC } from './coverage-viewer/coverage-viewer.c';
import { TestRunS } from './services/test-run.s';
import { TestCasesLayoutC } from './test-cases-layout/test-cases-layout.c';
import { TestCasesPageC } from './test-cases-page/test-cases-page.c';
import { TestRunPanelC } from './test-run-panel/test-run-panel.c';

const routes = [
    {
        path: 'layout',
        component: TestCasesLayoutC,
        canActivate: [AdminG],
    },
];

const components = [
    TestCasesLayoutC,
    TestCasesPageC,
    TestRunPanelC,
    CoverageViewerC,
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
        MonacoEditorModalM,
    ],
    declarations: [...components],
    exports: [...components],
    providers: [TestRunS],
})
export class TestCasesM {
}
