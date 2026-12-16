import { CommonModule } from '@angular/common';
import { NgModule } from '@angular/core';

// PrimeNG imports
import { TableModule } from 'primeng/table';
import { TreeModule } from 'primeng/tree';
import { ProgressSpinnerModule } from 'primeng/progressspinner';
import { TabViewModule } from 'primeng/tabview';
import { ConfirmDialogModule } from 'primeng/confirmdialog';
import { SplitterModule } from 'primeng/splitter';
import { TooltipModule as PrimeNgTooltipModule } from 'primeng/tooltip';
import { InputSwitchModule } from 'primeng/inputswitch';
import { DropdownModule } from 'primeng/dropdown';
import { MultiSelectModule } from 'primeng/multiselect';
import { TreeSelectModule } from 'primeng/treeselect';
import { CheckboxModule } from 'primeng/checkbox';
import { CalendarModule } from 'primeng/calendar';
import { ChipModule } from 'primeng/chip';
import { InputTextareaModule } from 'primeng/inputtextarea';
import { ToastModule } from 'primeng/toast';
import { ProgressBarModule } from 'primeng/progressbar';

const modules = [
    // PrimeNG modules
    TableModule,
    TreeModule,
    ProgressSpinnerModule,
    TabViewModule,
    ConfirmDialogModule,
    SplitterModule,
    PrimeNgTooltipModule,
    InputSwitchModule,
    DropdownModule,
    MultiSelectModule,
    TreeSelectModule,
    CheckboxModule,
    CalendarModule,
    ChipModule,
    InputTextareaModule,
    ToastModule,
    ProgressBarModule,
];
const directives = [];

@NgModule({
    imports: [
        CommonModule,
        ...modules,
    ],
    exports: [
        ...modules,
        ...directives,
    ],
    declarations: [
        ...directives,
    ],
})
export class ThirdPartySharedM {
}
