import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { RootG } from 'src/app/guards/root.g';
import { DepSetLayoutC } from './dep-set-layout/dep-set-layout.c';
import { SettingRowC } from './setting-row/setting-row.c';

const routes = [
    {
        path: '',
        component: DepSetLayoutC,
        canActivate: [RootG],
    },
];

const components = [
    DepSetLayoutC,
    SettingRowC,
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
export class DeploymentSettingsM {

}
