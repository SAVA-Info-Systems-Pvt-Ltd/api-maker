import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { DashRootNodesM } from '../dashboard/dash-root-nodes/dash-root-nodes.m';
import { DiagramComponent } from './diagram.c';
import { AppSharedM } from '../../shared/app-shared.m';
import { AdminG } from '../../guards/admin.g';

const routes = [
    {
        path: 'main',
        component: DiagramComponent,
        canActivate: [AdminG],
    },
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
        DashRootNodesM,
    ],
    declarations: [DiagramComponent],
    providers: [],
})
export class DiagramM {

}
