import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { AdminG } from '../../../guards/admin.g';
import { TsGenInterfacesLayoutC } from './ts-gen-interfaces-layout/ts-gen-interfaces-layout.c';

const routes = [
    {
        path: 'main',
        component: TsGenInterfacesLayoutC,
        canActivate: [AdminG],
    },
];

const components = [
    TsGenInterfacesLayoutC,
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
    ],
    declarations: [...components],
    exports: [...components],
    providers: [],
})
export class TsGenInterfacesM {

}
