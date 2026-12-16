import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { AdminG } from 'src/app/guards/admin.g';
import { WebSocketEventsM } from '../../api-info/web-socket-events/web-socket-events.m';
import { LogProfileLayoutC } from './logProfile-layout/logProfile-layout.c';
import { LogProfilesFormC } from './logProfiles/logProfiles-form/logProfiles-form.c';
import { LogProfilesC } from './logProfiles/logProfiles.c';
import { ApiCategoriesM } from '../../permissions/group/api-categories/api-categories.m';
import { SystemApiM } from '../../api-info/system-api/system-api-m';
import { FunctionManM } from '../../api-info/function-man/function-man-m';
import { DashboardM } from '../../dashboard/dashboard.m';
import { DbCellM } from '../../api-info/db-cell/db-cell.m';
import { SupportedApiM } from '../../permissions/group/supported-api/supported-api.m';
import { SchedulerManM } from '../../api-info/scheduler-man/scheduler-man-m';
import { AmEventsM } from '../../api-info/am-events/am-events.m';

const routes = [
    {
        path: 'main',
        component: LogProfileLayoutC,
        canActivate: [AdminG],
    },
];

const exportComponents = [LogProfileLayoutC];

const components = [
    ...exportComponents,
    LogProfileLayoutC,
    LogProfilesC,
    LogProfilesFormC,
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
        DashboardM,
        DbCellM,
        SupportedApiM,
        SystemApiM,
        FunctionManM,
        ApiCategoriesM,
        SchedulerManM,
        AmEventsM,
        WebSocketEventsM,
    ],
    declarations: [...components],
    exports: [...exportComponents],
    providers: [],
})
export class LogProfileM {

}
