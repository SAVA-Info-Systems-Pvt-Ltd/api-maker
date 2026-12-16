import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { DevAccLayoutC } from './dev-acc-layout/dev-acc-layout.c';
import { AdminG } from 'src/app/guards/admin.g';
import { DevUserC } from './dev-user/dev-user-c';
import { DevUserFormC } from './dev-user/dev-user-form/dev-user-form-c';

const routes = [
    {
        path: '',
        component: DevAccLayoutC,
        canActivate: [AdminG],
    },
];

const components = [
    DevAccLayoutC,
    DevUserC,
    DevUserFormC,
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
export class DevAccM {

}
