import { AppSharedM } from 'src/app/shared/app-shared.m';
import { RouterModule } from '@angular/router';
import { NgModule } from '@angular/core';
import { RedisDashboardC } from './redis-dashboard.c';
import { DashboardM } from '../dashboard.m';
import { RedisNewKeyFormC } from './redis-new-key-form/redis-new-key-form.c';
import { MonacoEditorModalM } from '../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.m';

const routes = [
    {
        path: '',
        component: RedisDashboardC,
    },
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
        DashboardM,
        MonacoEditorModalM,
    ],
    declarations: [RedisDashboardC, RedisNewKeyFormC],
    providers: [],
})
export class RedisDashboardM {

}
