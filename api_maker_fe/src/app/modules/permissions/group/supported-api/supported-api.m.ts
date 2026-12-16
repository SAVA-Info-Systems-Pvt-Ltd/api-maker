import { NgModule } from '@angular/core';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { SupportedApiC } from './supported-api.c';

const routes = [];

const components = [
    SupportedApiC,
];

@NgModule({
    imports: [
        AppSharedM,
    ],
    declarations: [...components],
    exports: [...components],
    providers: [],
})
export class SupportedApiM {

}
