import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from '../../shared/app-shared.m';

const routes = [
    {
        path: 'db-cell',
        loadChildren: () => import('./db-cell/db-cell.m').then(m => m.DbCellM),
    },
    {
        path: 'custom-api',
        loadChildren: () => import('./function-man/function-man-m').then(m => m.FunctionManM),
    },
    {
        path: 'am-events',
        loadChildren: () => import('./am-events/am-events.m').then(m => m.AmEventsM),
    },
    {
        path: 'web-socket-events',
        loadChildren: () => import('./web-socket-events/web-socket-events.m').then(m => m.WebSocketEventsM),
    },
    {
        path: 'system-api',
        loadChildren: () => import('./system-api/system-api-m').then(m => m.SystemApiM),
    },
    {
        path: 'schedulers',
        loadChildren: () => import('./scheduler-man/scheduler-man-m').then(m => m.SchedulerManM),
    },
    {
        path: 'process-initializers',
        loadChildren: () => import('./process-initializers/process-initializers.m').then(m => m.ProcessInitializersM),
    },
    {
        path: 'api-testing',
        loadChildren: () => import('./api-testing/api-testing.m').then(m => m.ApiTestingM),
    },
    {
        path: 'test-cases',
        loadChildren: () => import('./test-cases/test-cases.m').then(m => m.TestCasesM),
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
export class ApiInfoM {

}
