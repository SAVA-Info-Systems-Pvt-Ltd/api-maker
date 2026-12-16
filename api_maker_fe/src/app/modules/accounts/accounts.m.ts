import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from '../../shared/app-shared.m';

const routes = [
    {
        path: 'admin-users',
        loadChildren: () => import('./admin-user-m/admin-user-m').then(m => m.AdminUserM),
    },
    {
        path: 'dev-accounts',
        loadChildren: () => import('./dev-accounts/dev-acc.m').then(m => m.DevAccM),
    },
    {
        path: 'secret-management',
        loadChildren: () => import('./secret-management/secret-management.m').then(m => m.SecretManagementM),
    },
    {
        // Where the person is signed in : every person of the panel, from the menu of their name.
        path: 'active-sessions',
        loadChildren: () => import('./active-sessions/active-sessions.m').then(m => m.ActiveSessionsM),
    },
    {
        // How the panel looks for the person : every person of the panel, from the menu of their name.
        path: 'appearance',
        loadChildren: () => import('./appearance/appearance.m').then(m => m.AppearanceM),
    },
];

const components = [];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
    ],
    declarations: [...components],
    exports: [...components],
    providers: [],
})
export class AccountsM {

}
