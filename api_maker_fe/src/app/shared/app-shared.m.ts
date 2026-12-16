import { CommonModule } from '@angular/common';
import { NgModule } from '@angular/core';
import { FormsModule, ReactiveFormsModule } from '@angular/forms';
import { RouterModule } from '@angular/router';
import { ComponentsCM } from '../../../common/app/components-c.m';
import { MonacoEditorModalM } from '../../../common/app/components/monaco-editor-modal/monaco-editor-modal.m';
import { MomentPipe } from '../pipes/moment.pipe';
import { ConsoleLogsViewModelC } from './c/console-logs-view-model/console-logs-view-model.c';
import { AddIpModelC } from './c/deployment-hooks-form/add-ip-model/add-ip-model.c';
import { GitUnifiedDiffC } from './c/git-unified-diff/git-unified-diff.c';
import { HeaderC } from './c/header/header.c';
import { UserInfoC } from './c/user-info/user-info.c';
import { ThirdPartySharedM } from './third-party-shared.m';
import { MonacoEditorM } from '../../../common/app/components/monaco-editor/monaco-editor.m';
import { GitPullMigrationScriptModelC } from './c/git-pull-migration-script-model/git-pull-migration-script-model.c';
import { SecManFormC } from './c/sec-man-form/sec-man-form.c';
import { LocalClientSyncTokenC } from './c/local-client-sync-token/local-client-sync-token.c';
import { MfaSettingsC } from './c/mfa-settings/mfa-settings.c';
import { HookViewerDialogC } from './c/hook-viewer-dialog/hook-viewer-dialog.c';
import { GlobalSearchC } from './c/global-search/global-search.c';
import { LogLinkC } from './c/log-link/log-link.c';
import { CodeLanguagePickerC } from './c/code-language-picker/code-language-picker.c';
import { CodeLogoC } from './c/code-logo/code-logo.c';
import { CodeLanguageBadgeC } from './c/code-language-badge/code-language-badge.c';
import { SuggestInputC } from './c/suggest-input/suggest-input.c';
import { MigrationRecorderC } from './c/migration-recorder/migration-recorder.c';
import { HelpTipC } from '../modules/utility/sandbox-settings/help-tip-c/help-tip.c';
import { DbInstallDialogC } from './c/db-install-dialog/db-install-dialog.c';

const modules = [
    // angular modules
    FormsModule,
    ReactiveFormsModule,
    CommonModule,
    RouterModule,

    ComponentsCM,
    MonacoEditorM,

    ThirdPartySharedM,

];

const components = [
    HeaderC,
    UserInfoC,
    LocalClientSyncTokenC,
    MfaSettingsC,
    GitUnifiedDiffC,
    GitPullMigrationScriptModelC,
    SecManFormC,
    ConsoleLogsViewModelC,
    AddIpModelC,
    HookViewerDialogC,
    GlobalSearchC,
    LogLinkC,
    CodeLanguagePickerC,
    // The `?` help icon whose words show on hover : Sandbox Settings.
    HelpTipC,
    // "Install a database" : the page Database Installer and the Add Instance dialog.
    DbInstallDialogC,
];

const directives = [];

const pipes = [
    MomentPipe,
];

@NgModule({
    imports: [
        ...modules,
        MonacoEditorModalM, // No need to export it.
        CodeLogoC, // Standalone : the logos of the languages, for the components of this module and of the modules which import it.
        CodeLanguageBadgeC, // Standalone : the language and the runtime of a piece of code, for the grids and the dropdowns.
        SuggestInputC, // Standalone : a text input which proposes names (PrimeNG AutoComplete), in place of <input list> + <datalist>.
        MigrationRecorderC, // Standalone : where a change of a table or a database is recorded, so every server makes it.
    ],
    declarations: [
        ...components,
        ...pipes,
        ...directives,
    ],
    exports: [
        ...modules,
        ...components,
        CodeLogoC,
        CodeLanguageBadgeC,
        SuggestInputC,
        MigrationRecorderC,
        ...pipes,
        ...directives,
    ],
})
export class AppSharedM {
}
