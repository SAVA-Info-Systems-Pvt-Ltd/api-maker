import { NgModule } from '@angular/core';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { ApiCategoriesC } from './api-categories.c';

const routes = [];

const components = [
    ApiCategoriesC,
];

@NgModule({
    imports: [
        AppSharedM,
    ],
    declarations: [...components],
    exports: [...components],
    providers: [],
})
export class ApiCategoriesM {

}
