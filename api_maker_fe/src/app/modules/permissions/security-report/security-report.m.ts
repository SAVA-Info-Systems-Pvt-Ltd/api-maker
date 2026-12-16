import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AdminG } from 'src/app/guards/admin.g';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { SecurityFindingDetailC } from './security-finding-detail/security-finding-detail.c';
import { SecurityFixDialogC } from './security-fix-dialog/security-fix-dialog.c';
import { SecurityReportLayoutC } from './security-report-layout/security-report-layout.c';
import { SecurityReportPageC } from './security-report-page/security-report-page.c';

const routes = [
    {
        path: 'layout',
        component: SecurityReportLayoutC,
        canActivate: [AdminG],
    },
];

const components = [
    SecurityReportLayoutC,
    SecurityReportPageC,
    SecurityFindingDetailC,
    SecurityFixDialogC,
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
    ],
    declarations: [...components],
    exports: [...components],
    providers: [],
})
export class SecurityReportM {
}
