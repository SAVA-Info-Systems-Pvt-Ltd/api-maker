import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { RootG } from 'src/app/guards/root.g';
import { SecSetLayoutC } from './sec-set-layout/sec-set-layout.c';

const routes = [
    {
        path: '',
        component: SecSetLayoutC,
        canActivate: [RootG],
    },
];

const components = [
    SecSetLayoutC,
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
export class SecuritySettingsM {

}
