import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { AdminG } from 'src/app/guards/admin.g';
import { WebSocketEventsM } from '../../api-info/web-socket-events/web-socket-events.m';
import { GroupLayoutC } from './group-layout/group-layout.c';
import { GroupsFormC } from './groups/groups-form/groups-form.c';
import { GroupsC } from './groups/groups.c';
import { InsDbColC } from './ins-db-col/ins-db-col.c';
import { DashboardM } from '../../dashboard/dashboard.m';
import { SchemaFieldsC } from './schema-fields/schema-fields.c';
import { FunctionManM } from '../../api-info/function-man/function-man-m';
import { DbCellM } from '../../api-info/db-cell/db-cell.m';
import { SystemApiM } from '../../api-info/system-api/system-api-m';
import { ApiCategoriesM } from './api-categories/api-categories.m';
import { SupportedApiM } from './supported-api/supported-api.m';

const routes = [
    {
        path: 'group-layout',
        component: GroupLayoutC,
        canActivate: [AdminG],
    },
];

const exportComponents = [];

const components = [
    ...exportComponents,
    GroupLayoutC,
    GroupsC,
    GroupsFormC,
    SchemaFieldsC,
    InsDbColC,
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
        DashboardM,
        DbCellM,
        FunctionManM,
        SystemApiM,
        SupportedApiM,
        ApiCategoriesM,
        WebSocketEventsM,
    ],
    declarations: [...components],
    exports: [...exportComponents],
    providers: [],
})
export class GroupM {

}
