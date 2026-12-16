import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { RadioButtonModule } from 'primeng/radiobutton';
import { AdminG } from 'src/app/guards/admin.g';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { LogsC } from '../../../../../common/app/components/logs/logs.c';
import { MonacoEditorModalM } from '../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.m';
import { DatabasesMigrationFormM } from '../../utility/databases-migration/databases-migration-form/databases-migration-form.m';
import { DbCellM } from '../db-cell/db-cell.m';
import { FunManFormM } from '../function-man/fun-man-form/fun-man-form.m';
import { ProcessInitializersFormM } from '../process-initializers/process-initializers-form/process-initializers-form.m';
import { TokenGeneratorFormM } from '../../permissions/db-token-generator/token-generator-form/token-generator-form.m';
import { SchedulerManFormM } from '../scheduler-man/scheduler-man-w/scheduler-man-form/scheduler-man-form.m';
import { ApiListC } from './api-list/api-list.c';
import { ApiTestingStatesBtnC } from './api-list/api-testing-states/api-testing-states-btn.c';
import { ApiTestingStatesC } from './api-list/api-testing-states/api-testing-states.c';
import { FilterSectionInPanelC } from './api-list/filter-section-in-panel/filter-section-in-panel.c';
import { ApiToVersionsPipe } from './api-list/filter-section/api-to-versions.pipe';
import { ApiPathPartsPipe } from './api-list/filter-section/api-path-parts.pipe';
import { FilterSectionC } from './api-list/filter-section/filter-section.c';
import { HookOrderManagerC } from './api-list/hook-order-manager/hook-order-manager.c';
import { HookFormC } from './api-list/hooks/hook-form/hook-form.c';
import { HooksC } from './api-list/hooks/hooks.c';
import { IntegrationsC } from './api-list/integrations/integrations.c';
import { ApiTestingLayoutC } from './api-paths-layout/api-testing-layout.c';

const routes = [
    {
        path: 'testing',
        component: ApiTestingLayoutC,
        canActivate: [AdminG],
    },
];

const exportComponents = [
    FilterSectionC,
    FilterSectionInPanelC,
];

const components = [
    ApiTestingLayoutC,
    ApiListC,
    HooksC,
    HookFormC,
    IntegrationsC,
    HookOrderManagerC,
    ApiTestingStatesC,
    ApiTestingStatesBtnC,
];

const pipes = [
    ApiToVersionsPipe,
    ApiPathPartsPipe,
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
        DbCellM,
        FunManFormM,
        SchedulerManFormM,
        DatabasesMigrationFormM,
        MonacoEditorModalM,
        ProcessInitializersFormM,
        TokenGeneratorFormM,
        RadioButtonModule,
    ],
    declarations: [...components, ...exportComponents, ...pipes],
    exports: [...exportComponents, ApiListC, LogsC],
    providers: [],
})
export class ApiTestingM {

}
