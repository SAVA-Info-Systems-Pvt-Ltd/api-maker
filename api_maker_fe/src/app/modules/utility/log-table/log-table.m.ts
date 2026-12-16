import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AdminG } from 'src/app/guards/admin.g';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { LogDetailC } from './log-explorer/log-detail/log-detail.c';
import { LogExplorerC } from './log-explorer/log-explorer.c';

/**
 * `/utility/log-table/main` — the Log Explorer.
 *
 * The route keeps its old path so existing links, the navigation menu and the dashboard registry all
 * still point at it; only what it renders changed. This module is deliberately thin now: the screen
 * queries the log store directly through `LogS` instead of borrowing the instance / function / event /
 * scheduler pickers the old filter dialog needed, so none of those feature modules are imported any more.
 */
const routes = [
    {
        path: 'main',
        component: LogExplorerC,
        canActivate: [AdminG],
    },
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
    ],
    declarations: [
        LogExplorerC,
        LogDetailC,
    ],
})
export class LogTableM {
}
