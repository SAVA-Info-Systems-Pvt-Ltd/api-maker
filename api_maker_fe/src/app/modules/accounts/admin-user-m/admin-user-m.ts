import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { AdminUserLayoutC } from './admin-user-layout/admin-user-layout-c';
import { AdminUserFormC } from './admin-user/admin-user-form/admin-user-form-c';
import { AdminUserC } from './admin-user/admin-user-c';
import { RootG } from 'src/app/guards/root.g';

const routes = [
    {
        path: '',
        component: AdminUserLayoutC,
        canActivate: [RootG],
    },
];

const components = [
    AdminUserLayoutC,
    AdminUserC,
    AdminUserFormC,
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
export class AdminUserM {

}
