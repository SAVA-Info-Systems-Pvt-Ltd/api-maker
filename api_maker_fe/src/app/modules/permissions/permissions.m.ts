import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from '../../shared/app-shared.m';

const routes = [
    {
        path: 'group',
        loadChildren: () => import('./group/group.m').then(m => m.GroupM),
    },
    {
        path: 'api-user',
        loadChildren: () => import('./api-user-m/api-user.m').then(m => m.ApiUserM),
    },
    {
        path: 'auth-providers',
        loadChildren: () => import('./db-token-generator/db-token-generator.m').then(m => m.DBTokenGeneratorM),
    },
    {
        path: 'security-report',
        loadChildren: () => import('./security-report/security-report.m').then(m => m.SecurityReportM),
    },
];

const components = [];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
    ],
    declarations: [...components],
    exports: [...components],
    providers: [],
})
export class PermissionsM {

}
