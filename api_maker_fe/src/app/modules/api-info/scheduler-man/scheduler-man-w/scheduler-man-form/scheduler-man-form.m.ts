import { NgModule } from '@angular/core';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { SchedulerManFormC } from './scheduler-man-form.c';
import { IntervalsAddEditC } from '../intervals-add-edit/intervals-add-edit.c';
import { SchedulerRunPanelC } from '../scheduler-run-panel/scheduler-run-panel.c';
import { MonacoEditorModalM } from '../../../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.m';

const components = [
    SchedulerManFormC,
    IntervalsAddEditC,
    SchedulerRunPanelC,
];

@NgModule({
    imports: [
        AppSharedM,
        MonacoEditorModalM,
    ],
    declarations: [...components],
    exports: [...components],
    providers: [],
})
export class SchedulerManFormM {

}
