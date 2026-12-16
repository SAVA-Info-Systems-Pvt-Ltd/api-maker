import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from '../../shared/app-shared.m';

const routes = [
    {
        path: 'deployment-settings',
        loadChildren: () => import('./deployment-settings/deployment-settings.m').then(m => m.DeploymentSettingsM),
    },
    {
        path: 'security-settings',
        loadChildren: () => import('./security-settings/security-settings.m').then(m => m.SecuritySettingsM),
    },
];

const components = [];
const exports = [];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
    ],
    declarations: [...components, ...exports],
    exports: [...exports],
    providers: [],
})
export class RootSettingsM {

}
