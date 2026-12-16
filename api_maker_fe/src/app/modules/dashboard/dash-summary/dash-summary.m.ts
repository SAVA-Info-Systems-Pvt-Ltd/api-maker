import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { AdminG } from 'src/app/guards/admin.g';
import { DashboardM } from '../dashboard.m';
import { DashSummaryC } from './dash-summary.c';
import { LogProfileModelC } from './log-profile-model/log-profile-model.c';
import { StatisticsSummaryC } from './statistics-summary/statistics-summary.c';
import { RedisOverviewSummaryC } from './redis-overview-summary/redis-overview-summary.c';
import { LogInfoSummaryC } from './log-info-summary/log-info-summary.c';
import { DashRootNodesM } from '../dash-root-nodes/dash-root-nodes.m';

const routes = [
    {
        path: '',
        component: DashSummaryC,
        canActivate: [AdminG],
    },
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
        DashboardM,
        DashRootNodesM,
    ],
    declarations: [
        DashSummaryC,
        LogProfileModelC,
        StatisticsSummaryC,
        RedisOverviewSummaryC,
        LogInfoSummaryC],
    providers: [],
})
export class DashSummaryM {

}
