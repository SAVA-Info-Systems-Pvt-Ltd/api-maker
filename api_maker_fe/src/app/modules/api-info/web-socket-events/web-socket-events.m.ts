import { NgModule } from '@angular/core';
import { RouterModule, Routes } from '@angular/router';
import { ELocalStorage } from 'common/app/enums/ELocalStorage';
import { EViewMode } from 'common/app/enums/EViewMode';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { AdminG } from 'src/app/guards/admin.g';
import { ViewModeG } from 'src/app/guards/view-mode.g';
import { WebSocketEventsFormSecondC } from './web-socket-events-form-second/web-socket-events-form-second.c';
import { WebSocketEventsLayoutGridC } from './web-socket-events-layout-grid/web-socket-events-layout-grid.c';
import { WebSocketEventsLayoutTreeC } from './web-socket-events-layout-tree/web-socket-events-layout-tree.c';
import { WebSocketEventsManFormC } from './web-socket-events-man-form/web-socket-events-man-form.c';
import { WebSocketEventsGridC } from './web-socket-events-grid/web-socket-events-grid.c';
import { WebSocketEventsTreeC } from './web-socket-events-tree/web-socket-events-tree.c';

const routes: Routes = [
    {
        // ViewModeG redirects to whichever view the user last switched to;
        // 'layout-grid' stays the default when nothing is stored.
        path: '',
        pathMatch: 'full',
        canActivate: [ViewModeG],
        children: [],
        data: {
            viewModeKey: ELocalStorage.VIEW_MODE_WEB_SOCKET_EVENTS,
            defaultViewMode: EViewMode.TABLE,
            treePath: 'layout-tree',
            tablePath: 'layout-grid',
        },
    },
    {
        path: 'layout-tree',
        component: WebSocketEventsLayoutTreeC,
        canActivate: [AdminG],
    },
    {
        path: 'layout-grid',
        component: WebSocketEventsLayoutGridC,
        canActivate: [AdminG],
    },

];

const components = [
    WebSocketEventsManFormC,
    WebSocketEventsFormSecondC,

    WebSocketEventsGridC,
    WebSocketEventsLayoutGridC,

    WebSocketEventsTreeC,
    WebSocketEventsLayoutTreeC,
];

@NgModule({
    imports: [
        RouterModule.forChild(<any>routes),
        AppSharedM,
    ],
    declarations: [...components],
    exports: [...components],
    providers: [ViewModeG],
})
export class WebSocketEventsM {

}
