import { Component, Input, OnInit } from '@angular/core';
import { ISumDashRedisOverview } from '../../../../interfaces/shared/dashboard/ISummaryDashboard';

@Component({
    selector: 'app-redis-overview-summary',
    templateUrl: './redis-overview-summary.c.html',
    styles: [],
})
export class RedisOverviewSummaryC implements OnInit {
    @Input() redisOverview: ISumDashRedisOverview;

    constructor() {
    }

    ngOnInit() {
    }
}
