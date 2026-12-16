import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { AdminG } from 'src/app/guards/admin.g';
import { DashboardM } from '../../dashboard/dashboard.m';
import { ApiInfoM } from '../api-info.m';
import { IndexListC } from './collections/index-list/index-list.c';
import { DatabasesC } from './databases/databases.c';
import { DatabasesFormC } from './databases/databases-form/databases-form.c';
import { CollectionsC } from './collections/collections.c';
import { CollectionsFormC } from './collections/collections-form/collections-form.c';
import { CreateSchemaFormC } from './create-schema-form/create-schema-form.c';
import { DbCellCommonS } from './services/db-cell-common-s.service';
import { DbCellLayoutC } from './db-cell-layout/db-cell-layout.c';
import { InstanceApiSettingsC } from './instance-api-settings/instance-api-settings.c';
import { ColApiC } from './col-api/col-api.c';
import { BulkSchemaGeneratorC } from './databases/bulk-schema-generator/bulk-schema-generator.c';
import { TableDesignerC } from './table-designer/table-designer.c';
import { DropDialogC } from './drop-dialog/drop-dialog.c';
import { SchemaSyncDialogC } from './schema-sync-dialog/schema-sync-dialog.c';
import { MonacoEditorModalM } from '../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.m';

const routes = [
    {
        path: 'layout',
        component: DbCellLayoutC,
        canActivate: [AdminG],
    },
];

const exports = [
    DatabasesC,
    DatabasesFormC,
    CollectionsC,
    CollectionsFormC,
    IndexListC,
    CreateSchemaFormC,
    BulkSchemaGeneratorC,
    TableDesignerC,
    DropDialogC,
    SchemaSyncDialogC,
];

const components = [
    DbCellLayoutC,
    InstanceApiSettingsC,
    ColApiC,
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
        DashboardM,
        ApiInfoM,
        MonacoEditorModalM,
    ],
    declarations: [...components, ...exports],
    exports: [...exports],
    providers: [DbCellCommonS],
})
export class DbCellM {

}
