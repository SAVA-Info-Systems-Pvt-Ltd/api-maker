import { NgModule } from '@angular/core';
import { ExtraOptions, RouterModule, Routes } from '@angular/router';

const routes: Routes = [
    {
        path: 'dashboard',
        loadChildren: () => import('./modules/dashboard/dashboard.m').then(m => m.DashboardM),
    },
    {
        path: 'api-info',
        loadChildren: () => import('./modules/api-info/api-info.m').then(m => m.ApiInfoM),
    },
    {
        path: 'permissions',
        loadChildren: () => import('./modules/permissions/permissions.m').then(m => m.PermissionsM),
    },
    {
        path: 'accounts',
        loadChildren: () => import('./modules/accounts/accounts.m').then(m => m.AccountsM),
    },
    {
        path: 'diagram',
        loadChildren: () => import('./modules/diagram/diagram.m').then(m => m.DiagramM),
    },
    {
        path: 'utility',
        loadChildren: () => import('./modules/utility/utility.m').then(m => m.UtilityM),
    },
    {
        path: 'ssr-websites',
        loadChildren: () => import('./modules/ssr-websites/ssr-websites.m').then(m => m.SsrWebsitesM),
    },
    {
        path: 'supabase',
        loadChildren: () => import('./modules/supabase/supabase.m').then(m => m.SupabaseM),
    },
    {
        path: 'root-settings',
        loadChildren: () => import('./modules/root-settings/root-settings.m').then(m => m.RootSettingsM),
    },
    {
        path: '',
        loadChildren: () => import('./modules/auth/auth.m').then(m => m.AuthM),
    },
];

const config: ExtraOptions = {
    // useHash: true,
    // enableTracing: true,
};

@NgModule({
    imports: [RouterModule.forRoot(routes, config)],
    exports: [RouterModule],
})
export class AppRoutingM {
}
