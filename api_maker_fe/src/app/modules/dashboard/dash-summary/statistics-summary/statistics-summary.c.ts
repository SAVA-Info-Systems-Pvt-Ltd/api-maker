import { Component, Input, OnInit } from '@angular/core';
import { IAdminDashboards } from '../../../../interfaces/shared/models/IAdminDashboards';

@Component({
    selector: 'app-statistics-summary',
    templateUrl: './statistics-summary.c.html',
    styles: [],
})
export class StatisticsSummaryC implements OnInit {
    @Input() statistics: IAdminDashboards;

    constructor() {
    }

    ngOnInit() {
    }
}
