import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AdminG } from 'src/app/guards/admin.g';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { DBTokenGeneratorGridC } from './db-token-generator-grid/db-token-generator-grid.c';
import { DBTokenGeneratorLayoutC } from './db-token-generator-layout/db-token-generator-layout.c';
import { TokenGeneratorFormM } from './token-generator-form/token-generator-form.m';

const routes = [
    {
        path: 'layout',
        component: DBTokenGeneratorLayoutC,
        canActivate: [AdminG],
    },
];

const components = [
    DBTokenGeneratorLayoutC,
    DBTokenGeneratorGridC,
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
        TokenGeneratorFormM,
    ],
    declarations: [...components],
    exports: [...components],
    providers: [],
})
export class DBTokenGeneratorM {

}
