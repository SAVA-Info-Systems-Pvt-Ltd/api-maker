import { NgModule } from '@angular/core';
import { RouterModule, Routes } from '@angular/router';
import { LoginC } from './login/login.c';
import { AppSharedM } from '../../shared/app-shared.m';
import { LoginG } from '../../guards/login.g';

const routes: Routes = [
    {
        path: '',
        component: LoginC,
        canActivate: [LoginG],
        data: { mode: 'LOGIN' },
    },
    {
        path: 'login',
        component: LoginC,
        canActivate: [LoginG],
        data: { mode: 'LOGIN' },
    },
    {
        path: 'forgot-password',
        component: LoginC,
        canActivate: [],
        data: { mode: 'FORGOT_PASSWORD' },
    },
    {
        // There is no register page any more : an old link or bookmark lands on the login page.
        path: 'register',
        redirectTo: 'login',
        pathMatch: 'full',
    },
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
    ],
    declarations: [LoginC],
    providers: [],
})
export class AuthM {

}
