import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { AdminG } from '../../../guards/admin.g';
import { UtilityClassesLayoutC } from './utility-classes-layout/utility-classes-layout.c';

const routes = [
    {
        path: 'utility-classes-internal/main',
        component: UtilityClassesLayoutC,
        canActivate: [AdminG],
    },
];

const components = [
    UtilityClassesLayoutC,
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
export class UtilityClassesM {

}
