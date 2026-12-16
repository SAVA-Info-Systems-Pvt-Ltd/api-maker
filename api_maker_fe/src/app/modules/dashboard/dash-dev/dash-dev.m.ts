import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { DashDevC } from './dash-dev.c';
import { DashboardM } from '../dashboard.m';
import { AdminG } from '../../../guards/admin.g';

const routes = [
    {
        path: '',
        component: DashDevC,
        canActivate: [AdminG],
    },
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
        DashboardM,
    ],
    declarations: [DashDevC],
    providers: [],
})
export class DashDevM {

}
