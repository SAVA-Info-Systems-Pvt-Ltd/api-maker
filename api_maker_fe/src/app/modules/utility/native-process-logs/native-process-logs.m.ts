import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { AdminG } from '../../../guards/admin.g';
import { NativeProcessLogsC } from './native-process-logs.c';

const routes = [
    {
        path: '',
        component: NativeProcessLogsC,
        canActivate: [AdminG],
    },
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
    ],
    declarations: [NativeProcessLogsC],
    exports: [NativeProcessLogsC],
    providers: [],
})
export class NativeProcessLogsM {

}
