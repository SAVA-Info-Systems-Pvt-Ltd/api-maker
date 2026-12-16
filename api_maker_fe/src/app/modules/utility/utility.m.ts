import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from '../../shared/app-shared.m';

const routes = [
    {
        path: 'log-table',
        loadChildren: () => import('./log-table/log-table.m').then(m => m.LogTableM),
    },
    // {path: 'log-text', loadChildren: () => import('./log-text/log-text.m').then(m => m.LogTextM)},
    {
        path: 'sandbox-settings',
        loadChildren: () => import('./sandbox-settings/sandbox-settings.m').then(m => m.SandboxSettingsM),
    },
    {
        path: 'database-installer',
        loadChildren: () => import('./database-installer/database-installer.m').then(m => m.DatabaseInstallerM),
    },
    {
        path: 'utility-classes',
        loadChildren: () => import('./utility-classes/utility-classes.m').then(m => m.UtilityClassesM),
    },
    {
        path: 'log-profile',
        loadChildren: () => import('./logProfile/logProfile.m').then(m => m.LogProfileM),
    },
    {
        path: 'native-process-logs',
        loadChildren: () => import('./native-process-logs/native-process-logs.m').then(m => m.NativeProcessLogsM),
    },
    {
        path: 'system-migration',
        loadChildren: () => import('./databases-migration/databases-migration.m').then(m => m.DatabasesMigrationM),
    },
    {
        path: 'auto-increment',
        loadChildren: () => import('./auto-increment/auto-increment.m').then(m => m.AutoIncrementM),
    },
    {
        path: 'ts-gen-interfaces',
        loadChildren: () => import('./ts-gen-interfaces/ts-gen-interfaces.m').then(m => m.TsGenInterfacesM),
    },
    {
        path: 'deploy-api-maker',
        loadChildren: () => import('./deploy-api-maker/deploy-api-maker.m').then(m => m.DeployApiMakerM),
    },
    {
        path: 'git',
        loadChildren: () => import('./git/git.m').then(m => m.GitM),
    },
    {
        path: 'cicd',
        loadChildren: () => import('./cicd/cicd.m').then(m => m.CicdM),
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
export class UtilityM {

}
