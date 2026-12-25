import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AdminG } from 'src/app/guards/admin.g';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { ApiTestingM } from '../../api-info/api-testing/api-testing.m';
import { SandboxSettingsC } from './sandbox-settings-c/sandbox-settings.c';
import { AllowedOriginC } from './allowed-origin-c/allowed-origin.c';
import { NativeLanguagesC } from './native-languages-c/native-languages.c';
import { SandboxCapacityC } from './sandbox-capacity-c/sandbox-capacity.c';
import { DenoPermissionsC } from './deno-permissions-c/deno-permissions.c';
import { EdgeFunctionsC } from './edge-functions-c/edge-functions.c';
import { SandboxResourcesC } from './sandbox-resources-c/sandbox-resources.c';

const routes = [
    {
        path: 'main',
        component: SandboxSettingsC,
        canActivate: [AdminG],
    },
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
        ApiTestingM,
    ],
    // The help icon (`app-help-tip-c`) comes from AppSharedM : other pages use it too.
    declarations: [SandboxSettingsC, AllowedOriginC, NativeLanguagesC, SandboxCapacityC, DenoPermissionsC, EdgeFunctionsC, SandboxResourcesC],
    exports: [
    ],
    providers: [],
})
export class SandboxSettingsM {

}
