import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { FileUploadModule } from 'primeng/fileupload';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { AdminG } from '../../../guards/admin.g';
import { DeployApiMakerC } from './deploy-api-maker.c';
import { EngineHookFormC } from './engine-hooks/engine-hook-form.c';
import { EngineHooksC } from './engine-hooks/engine-hooks.c';

const routes = [
    {
        path: '',
        component: DeployApiMakerC,
        canActivate: [AdminG],
    },
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
        FileUploadModule,
    ],
    declarations: [DeployApiMakerC, EngineHooksC, EngineHookFormC],
    exports: [DeployApiMakerC],
    providers: [],
})
export class DeployApiMakerM {

}
