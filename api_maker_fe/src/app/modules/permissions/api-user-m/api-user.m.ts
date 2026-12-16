import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { AdminG } from 'src/app/guards/admin.g';
import { ApiUserLayoutC } from './api-user-layout/api-user-layout.c';
import { ApiUserFormC } from './api-user/api-user-form/api-user-form.c';
import { ApiUserC } from './api-user/api-user.c';
import { ApiGroupListC } from './api-group-list/api-group-list-c';

const routes = [
    {
        path: 'layout',
        component: ApiUserLayoutC,
        canActivate: [AdminG],
    },
];

const components = [
    ApiUserLayoutC,
    ApiUserC,
    ApiUserFormC,
    ApiGroupListC,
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
export class ApiUserM {

}
