import { AppSharedM } from 'src/app/shared/app-shared.m';
import { DashRootC } from './dash-root.c';
import { RootG } from 'src/app/guards/root.g';
import { RouterModule } from '@angular/router';
import { CounterBlockC } from './counter-block/counter-block.c';
import { NgModule } from '@angular/core';

const routes = [
    {
        path: '',
        component: DashRootC,
        canActivate: [RootG],
    },
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
    ],
    declarations: [DashRootC, CounterBlockC],
    providers: [],
    exports: [DashRootC],
})
export class DashRootM {

}
