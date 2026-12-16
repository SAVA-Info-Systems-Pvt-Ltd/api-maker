import { NgModule } from '@angular/core';
import { RouterModule, Routes } from '@angular/router';
import { ELocalStorage } from 'common/app/enums/ELocalStorage';
import { EViewMode } from 'common/app/enums/EViewMode';
import { TagModule } from 'primeng/tag';
import { AdminG } from 'src/app/guards/admin.g';
import { ViewModeG } from 'src/app/guards/view-mode.g';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { CustomApiGridC } from './custom-api-grid/custom-api-grid.c';
import { CustomApiTreeC } from './custom-api-tree/custom-api-tree.c';
import { FunManFormM } from './fun-man-form/fun-man-form.m';
import { FunManLayoutTreeC } from './fun-man-layout-tree/fun-man-layout-tree.c';
import { FunManLayoutC } from './fun-man-layout/fun-man-layout.c';
import { NgOptimizedImage } from '@angular/common';

const routes: Routes = [
    {
        // ViewModeG redirects to whichever view the user last switched to;
        // 'functions-tree' stays the default when nothing is stored.
        path: '',
        pathMatch: 'full',
        canActivate: [ViewModeG],
        children: [],
        data: {
            viewModeKey: ELocalStorage.VIEW_MODE_CUSTOM_API,
            defaultViewMode: EViewMode.TREE,
            treePath: 'functions-tree',
            tablePath: 'functions',
        },
    },
    {
        path: 'functions-tree',
        component: FunManLayoutTreeC,
        canActivate: [AdminG],
    },
    {
        path: 'functions',
        component: FunManLayoutC,
        canActivate: [AdminG],
    },
];

const components = [
    FunManLayoutC,
    FunManLayoutTreeC,

    CustomApiGridC,
    CustomApiTreeC,
];

@NgModule({
    imports: [
        RouterModule.forChild(<any>routes),
        AppSharedM,
        FunManFormM,
        TagModule,
        NgOptimizedImage,
    ],
    declarations: [...components],
    exports: [...components],
    providers: [ViewModeG],
})
export class FunctionManM {

}
