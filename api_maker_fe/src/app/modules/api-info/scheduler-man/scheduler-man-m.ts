import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { SchedulerManLayoutC } from './scheduler-man-layout/scheduler-man-layout.c';
import { AdminG } from 'src/app/guards/admin.g';
import { SchedulerManWC } from './scheduler-man-w/scheduler-man-w.c';
import { SchedulerManFormM } from './scheduler-man-w/scheduler-man-form/scheduler-man-form.m';

const routes = [
    {
        path: 'scheduler-layout',
        component: SchedulerManLayoutC,
        canActivate: [AdminG],
    },
];

const components = [
    SchedulerManLayoutC,
    SchedulerManWC,
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
        SchedulerManFormM,
    ],
    declarations: [...components],
    exports: [...components],
    providers: [],
})
export class SchedulerManM {

}
