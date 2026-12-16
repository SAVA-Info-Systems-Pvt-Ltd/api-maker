import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { EventManLayoutTreeC } from './event-man-layout-tree/event-man-layout-tree.c';
import { EventManLayoutC } from './event-man-layout/event-man-layout.c';
import { AdminG } from 'src/app/guards/admin.g';
import { EventListenerFormC } from './event-listener-form/event-listener-form.c';
import { EventListenersWC } from './event-listeners-w/event-listeners-w.c';
import { EventManFormC } from './event-man-form/event-man-form.c';
import { EventTriggerModalC } from './event-man-form/event-trigger-modal/event-trigger-modal.c';
import { ApiGridC } from './event-man-form/event-trigger-modal/api-grid/api-grid.c';
import { EventsGridC } from './events-grid/events-grid.c';
import { EventsTreeC } from './events-tree/events-tree.c';

const routes = [
    {
        path: '',
        redirectTo: 'layout-tree',
        pathMatch: 'full',
    },
    {
        path: 'layout-tree',
        component: EventManLayoutTreeC,
        canActivate: [AdminG],
    },
    {
        path: 'layout',
        component: EventManLayoutC,
        canActivate: [AdminG],
    },

];

const components = [
    EventManLayoutC,
    EventManLayoutTreeC,

    EventListenersWC,
    EventListenerFormC,
    EventManFormC,
    EventsGridC,
    EventsTreeC,
    EventTriggerModalC,
    ApiGridC,
];

@NgModule({
    imports: [
        RouterModule.forChild(<any>routes),
        AppSharedM,
    ],
    declarations: [...components],
    exports: [...components],
    providers: [],
})
export class AmEventsM {

}
