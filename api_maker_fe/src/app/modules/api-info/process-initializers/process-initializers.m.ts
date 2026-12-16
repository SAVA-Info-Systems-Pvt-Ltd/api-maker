import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { AdminG } from '../../../guards/admin.g';
import { ProcessInitializersLayoutC } from './process-initializers-layout/process-initializers-layout.c';
import { ProcessInitializersListC } from './process-initializers-list/process-initializers-list.c';
import { ProcessInitializersFormM } from './process-initializers-form/process-initializers-form.m';

const routes = [
    {
        path: 'main',
        component: ProcessInitializersLayoutC,
        canActivate: [AdminG],
    },
];

const components = [
    ProcessInitializersLayoutC,
    ProcessInitializersListC,

];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
        ProcessInitializersFormM,
    ],
    declarations: [...components],
    exports: [...components],
    providers: [],
})
export class ProcessInitializersM {

}
