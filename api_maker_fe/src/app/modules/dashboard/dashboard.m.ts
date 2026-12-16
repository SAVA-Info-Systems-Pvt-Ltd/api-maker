import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from '../../shared/app-shared.m';
import { AdminOrDevOrRootG } from '../../guards/adminOrDevOrRoot.g';
import { InstancesC } from './dash-common/instances/instances.c';
import { InstancesFormC } from './dash-common/instances/instances-form/instances-form.c';
// The compact dialog serves the databases card of the db cell (which imports this module) and the instances card.
import { DatabaseCompactC } from '../api-info/db-cell/databases/database-compact/database-compact.c';

const routes = [
    {
        path: 'root',
        loadChildren: () => import('./dash-root/dash-root.m').then(m => m.DashRootM),
    },
    {
        path: 'redis-dashboard',
        loadChildren: () => import('./redis-dashboard/redis-dashboard.m').then(m => m.RedisDashboardM),
    },
    {
        path: 'summary-dashboard',
        loadChildren: () => import('./dash-summary/dash-summary.m').then(m => m.DashSummaryM),
    },
    {
        path: 'developer',
        loadChildren: () => import('./dash-dev/dash-dev.m').then(m => m.DashDevM),
    },
    {
        path: 'welcome',
        loadChildren: () => import('./am-welcome/am-welcome.m').then(m => m.AmWelcomeM),
    },
];

const components = [
    InstancesC,
    InstancesFormC,
    DatabaseCompactC,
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
export class DashboardM {

}
