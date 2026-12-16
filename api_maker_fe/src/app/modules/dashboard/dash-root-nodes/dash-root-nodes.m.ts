import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { AdminG } from '../../../guards/admin.g';
import { DashRootNodesC } from './dash-root-nodes.c';

const routes = [
    {
        path: '',
        component: DashRootNodesC,
        canActivate: [AdminG],
    },
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
    ],
    declarations: [DashRootNodesC],
    exports: [DashRootNodesC],
    providers: [],
})
export class DashRootNodesM {

}
