import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { AdminG } from '../../../guards/admin.g';
import { AutoIncrementListC } from './auto-increment-list/auto-increment-list.c';

const routes = [
    {
        path: 'main',
        component: AutoIncrementListC,
        canActivate: [AdminG],
    },
];

const components = [
    AutoIncrementListC,
];
const exports = [];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
    ],
    declarations: [...components, ...exports],
    exports: [...exports],
    providers: [],
})
export class AutoIncrementM {

}
