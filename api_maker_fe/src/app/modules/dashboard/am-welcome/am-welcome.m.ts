import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { AdminG } from '../../../guards/admin.g';
import { AmWelcomeC } from './am-welcome.c';

const routes = [
    {
        path: '',
        component: AmWelcomeC,
        canActivate: [AdminG],
    },
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
    ],
    declarations: [AmWelcomeC],
    providers: [],
})
export class AmWelcomeM {

}
