import { CommonModule } from '@angular/common';
import { NgModule } from '@angular/core';
import { FormsModule, ReactiveFormsModule } from '@angular/forms';
import { TooltipModule } from 'primeng/tooltip';
import { TreeModule } from 'primeng/tree';
import { BodyC } from './components/body/body.c';
import { BulkEditGeneratorC } from './components/bulk-edit-generator/bulk-edit-generator.c';
import { DocsLoadingC } from './components/docs-loading/docs-loading.c';
import { FindNpmPackageC } from './components/find-npm-package/find-npm-package.c';
import { LogsC } from './components/logs/logs.c';
import { ParamFillerC } from './components/param-filler/param-filler.c';
import { PojoGenC } from './components/pojo-gen/pojo-gen.c';
import { QuillEditorC } from './components/quill-editor/quill-editor.c';
import { ResponseC } from './components/response/response.c';
import { SandboxSettingsPkgVersionsModalC } from './components/sandbox-settings-pkg-versions-modal/sandbox-settings-pkg-versions-modal.c';
import { UtilityClassesFormC } from './components/utility-classes-form/utility-classes-form.c';
import { UtilityClassesListC } from './components/utility-classes-list/utility-classes-list.c';
import { UtilityClassesModalC } from './components/utility-classes-modal/utility-classes-modal.c';
import { VersionManWC } from './components/version-man-w/version-man-w.c';
import { VersionsModalC } from './components/versions-modal/versions-modal.c';
import { DigitOnlyDirective } from './directives/digit-only.directive';
import { DlgDirective } from './directives/dlg.directive';
import { FileInputValueAccessorDirective } from './directives/file-input-value-accessor.directive';
import { SavaNoDblClickDirective } from './directives/sava-no-dbl-click.directive';
import { InitialsPipe } from './pipes/initials.pipe';
import { NumberWithCommaPipe } from './pipes/number-with-comma.pipe';
import { SafeHtmlPipe } from './pipes/safe-html.pipe';
import { SearchPipe } from './pipes/search.pipe';
import { ShortcutPipe } from './pipes/shortcut.pipe';
import { TwoPrecisionPipe } from './pipes/two-precision.pipe';
import { UtilityClassesNewAddModelC } from './components/utility-classes-new-add-model/utility-classes-new-add-model.c';
import { InsertCodeModalC } from './components/insert-code-modal/insert-code-modal.c';
import { GitHistoryBtnC } from './components/git-item-history/git-history-btn.c';
import { GitItemHistoryC } from './components/git-item-history/git-item-history.c';
import { MonacoEditorM } from './components/monaco-editor/monaco-editor.m';
import { MonacoEditorModalM } from './components/monaco-editor-modal/monaco-editor-modal.m';
import { TestCaseNewAddModelC } from './components/am-test-cases/test-case-new-add-model/test-case-new-add-model.c';
import { TestCaseViewResultCompareC } from './components/am-test-cases/test-case-view-result-compare/test-case-view-result-compare.c';
import { CloneApiModalC } from './components/clone-api-modal/clone-api-modal.c';
import { TestCaseMocksEditorC } from './components/am-test-cases/test-case-mocks-editor/test-case-mocks-editor.c';
import { SystemLogsListC } from './components/system-logs/system-logs-list/system-logs-list.c';
import { SystemLogsModelC } from './components/system-logs/system-logs-model/system-logs-model.c';
import { MomentPipe } from './pipes/moment.pipe';
import { ThemeIconPipe } from './pipes/theme-icon.pipe';
import {
    ConfirmationDialogOUserInputC,
} from './components/confirmation-dialog-user-input/confirmation-dialog-user-input.c';
import { DlgStatusC } from './components/dlg-status/dlg-status.c';

// PrimeNg Modules
import { TableModule } from 'primeng/table';
import { ProgressSpinnerModule } from 'primeng/progressspinner';
import { CheckboxModule } from 'primeng/checkbox';
import { DropdownModule } from 'primeng/dropdown';
import { SplitterModule } from 'primeng/splitter';
import { TabViewModule } from 'primeng/tabview';
import { DialogModule } from 'primeng/dialog';
import { CodeLogoC } from '../../src/app/shared/c/code-logo/code-logo.c';
import { CodeLanguageBadgeC } from '../../src/app/shared/c/code-language-badge/code-language-badge.c';

const directives = [
    DigitOnlyDirective,
    DlgDirective,
    FileInputValueAccessorDirective,
    SavaNoDblClickDirective,
];

const pipes = [
    InitialsPipe,
    NumberWithCommaPipe,
    SafeHtmlPipe,
    SearchPipe,
    ShortcutPipe,
    TwoPrecisionPipe,
    MomentPipe,
    ThemeIconPipe,
];

const components = [
    GitItemHistoryC,
    GitHistoryBtnC,
    ConfirmationDialogOUserInputC,
    DlgStatusC,
    QuillEditorC,
    VersionsModalC,
    SandboxSettingsPkgVersionsModalC,
    ParamFillerC,
    BodyC,
    PojoGenC,
    ResponseC,
    LogsC,
    BulkEditGeneratorC,
    UtilityClassesFormC,
    UtilityClassesModalC,
    UtilityClassesListC,
    UtilityClassesNewAddModelC,
    VersionManWC,
    FindNpmPackageC,
    DocsLoadingC,
    InsertCodeModalC,
    TestCaseNewAddModelC,
    TestCaseViewResultCompareC,
    CloneApiModalC,
    TestCaseMocksEditorC,
    SystemLogsListC,
    SystemLogsModelC,
];

@NgModule({
    declarations: [
        ...directives,
        ...pipes,
        ...components,
    ],
    imports: [
        CommonModule,
        FormsModule,
        ReactiveFormsModule,

        MonacoEditorM,
        MonacoEditorModalM,

        // PrimeNGModules
        TableModule,
        ProgressSpinnerModule,
        DropdownModule,
        CheckboxModule,
        SplitterModule,
        TooltipModule,
        TreeModule,
        TabViewModule,
        DialogModule,
        // The logos of the languages and of the runtimes (the filter of the utility classes).
        CodeLogoC,
        // The language and the runtime of a piece of code (the rows of the utility classes, the items a test case is written for).
        CodeLanguageBadgeC,
    ],
    exports: [
        ...directives,
        ...pipes,
        ...components,
    ],
    providers: [
    ],
})
export class ComponentsCM {
}
