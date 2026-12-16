import { ChangeDetectorRef, Component, OnDestroy, OnInit } from '@angular/core';
import { ISubscription } from 'rxjs-compat/Subscription';
import { AuthCS } from '../../../../../common/app/services/auth-c.s';
import { GeneralCS } from '../../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../../common/app/services/notification-c.s';
import { IUser } from '../../../interfaces/shared/models/IUser';
import { AdminDashboardsS } from '../../../services/models/admin-dashboards.s';
import { InstanceS } from '../../../services/models/instance.s';
import { LogProfileS } from '../../../services/models/logProfile.s';
import { ConstantsS } from '../../../services/utils/constants.s';
import { EventCenterS } from '../../../services/utils/event-center.s';

declare let ApexCharts: any;

@Component({
    selector: 'app-dash-summary',
    templateUrl: './dash-summary.c.html',
    styles: [`
        .main-container {
            height: calc(100vh - 48px);
            overflow: auto;
        }

        /* Square box grid overlay behind the page (same as the welcome dashboard). Fades toward edges. */
        .summary-bg { position: relative; }
        .summary-bg::before {
            content: "";
            position: fixed;
            inset: 0;
            pointer-events: none;
            z-index: 0;
            background-image:
                var(--am-grad-grid-x),
                var(--am-grad-grid-y);
            background-size: 56px 56px;
            -webkit-mask-image: var(--am-grad-grid-fade);
            mask-image: var(--am-grad-grid-fade);
        }
        .summary-bg > * { position: relative; z-index: 1; }

        #chart {
            max-width: 650px;
            margin: 35px auto;
        }
    `],
})
export class DashSummaryC implements OnInit, OnDestroy {
    // summaryDashboard: ISummaryDashboard;
    // statistics: IAdminDashboards;
    // logProfileName: string;
    loading = { grid: false };
    subscriptions: ISubscription[] = [];

    constructor(private ns: NotificationCS,
                private instanceS: InstanceS,
                private adminDashboardsS: AdminDashboardsS,
                private logProfileS: LogProfileS,
                private authCS: AuthCS<IUser>,
                public constantsS: ConstantsS,
                public eventCenterS: EventCenterS,
                private generalCS: GeneralCS,
                private cd: ChangeDetectorRef,
                public generalS: GeneralCS) {
    }

    async ngOnInit() {
        // this.loadLineChart();
        // this.loadLogProfileData();
        // this.summaryDashboard = (<any>await this.instanceS.dashboardData().toPromise()).data;
        // this.statistics = await this.adminDashboardsS.getAdminDashboard();
        // if (this.statistics) this.processAdminDashboardForView(this.statistics);
        // this.subscriptions.push(this.eventCenterS.dashboard.refreshGrid.subscribe((data: any) => {
        //     if (!data) return;
        //     this.loadLogProfileData();
        // }));
        this.generalS.setNewTitle('Servers');
    }

    // private processAdminDashboardForView(dashboard: IAdminDashboards) {
    //     if (dashboard.minLatencyOfNormalSuccessApi === 99999999) dashboard.minLatencyOfNormalSuccessApi = 0;
    //     if (dashboard.minLatencyOfNormalErrorApi === 99999999) dashboard.minLatencyOfNormalErrorApi = 0;
    //     if (dashboard.minLatencyOfCacheSuccessApi === 99999999) dashboard.minLatencyOfCacheSuccessApi = 0;
    //     if (dashboard.minLatencyOfCacheErrorApi === 99999999) dashboard.minLatencyOfCacheErrorApi = 0;
    //
    //     if (dashboard.avgLatencyOfNormalSuccessApi) dashboard.avgLatencyOfNormalSuccessApi = _.round(dashboard.avgLatencyOfNormalSuccessApi, 2);
    //     if (dashboard.avgLatencyOfNormalErrorApi) dashboard.avgLatencyOfNormalErrorApi = _.round(dashboard.avgLatencyOfNormalErrorApi, 2);
    //     if (dashboard.avgLatencyOfCacheSuccessApi) dashboard.avgLatencyOfCacheSuccessApi = _.round(dashboard.avgLatencyOfCacheSuccessApi, 2);
    //     if (dashboard.avgLatencyOfCacheErrorApi) dashboard.avgLatencyOfCacheErrorApi = _.round(dashboard.avgLatencyOfCacheErrorApi, 2);
    // }
    //
    // async loadLineChart() {
    //     const options = {
    //         series: [{
    //             name: 'XYZ MOTORS',
    //             data: [28, 15, 20, 36, 10, 32, 50, 80],
    //         }],
    //         chart: {
    //             type: 'area',
    //             stacked: false,
    //             height: 350,
    //             zoom: {
    //                 type: 'x',
    //                 enabled: true,
    //                 autoScaleYaxis: true,
    //             },
    //             toolbar: {
    //                 autoSelected: 'zoom',
    //             },
    //         },
    //         dataLabels: {
    //             enabled: false,
    //         },
    //         markers: {
    //             size: 0,
    //         },
    //         title: {
    //             text: 'Stock Price Movement',
    //             align: 'left',
    //             style: {
    //                 fontSize: '14px',
    //                 fontWeight: 'bold',
    //                 fontFamily: undefined,
    //                 color: '#b0b0b0',
    //             },
    //         },
    //         fill: {
    //             type: 'gradient',
    //             gradient: {
    //                 shadeIntensity: 1,
    //                 inverseColors: false,
    //                 opacityFrom: 0.5,
    //                 opacityTo: 0,
    //                 stops: [0, 90, 100],
    //             },
    //         },
    //         yaxis: {
    //             labels: {
    //                 formatter: (val) => {
    //                     return (val / 1000000).toFixed(0);
    //                 },
    //                 style: {
    //                     colors: ['#b0b0b0'],
    //                     fontSize: '12px',
    //                 },
    //             },
    //             title: {
    //                 text: 'Price',
    //                 style: {
    //                     fontSize: '14px',
    //                     fontWeight: 'bold',
    //                     fontFamily: undefined,
    //                     color: '#b0b0b0',
    //                 },
    //             },
    //         },
    //         xaxis: {
    //             type: ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul'],
    //         },
    //         tooltip: {
    //             shared: false,
    //             y: {
    //                 formatter: (val) => {
    //                     return (val / 1000000).toFixed(0);
    //                 },
    //             },
    //             style: {
    //                 colors: ['#b0b0b0'],
    //                 fontSize: '12px',
    //             },
    //         },
    //     };
    //
    //     const chart = new ApexCharts(document.querySelector('#chart'), options);
    //     chart.render();
    // }
    //
    // async loadLogProfileData() {
    //     const query: IQueryFormat = {
    //         find: <ILogProfile_P>{
    //             user: <any>this.authCS.getUserId(),
    //             active: true,
    //             isDefault: true,
    //         },
    //         select: <ILogProfile_S>{ name: 1, active: 1, isDefault: 1 },
    //     };
    //
    //     const res: ILogProfile = (<any>await this.logProfileS.query<ILogProfile[]>(query).toPromise()).data;
    //     this.logProfileName = res[0]?.name;
    // }

    ngOnDestroy(): void {
        this.generalCS.unsubscribe(this.subscriptions);
    }
}
