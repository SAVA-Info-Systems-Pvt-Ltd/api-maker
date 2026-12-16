import { CommonModule } from '@angular/common';
import { NgModule } from '@angular/core';
import { AuthCS } from './services/auth-c.s';
import { ConstantsCS } from './services/constants-c.s';
import { DataProviderCS } from './services/data-provider-c.s';
import { EventCenterCS } from './services/event-center-c.s';
import { FEStoreCS } from './services/fe-store-c.s';
import { GeneralCS } from './services/general-c.s';
import { MonacoCS } from './services/monaco-c.s';
import { NavigationCS } from './services/navigation-c.s';
import { NotificationCS } from './services/notification-c.s';
import { ThemeCS } from './services/theme-c.s';
import { UtilityCS } from './services/fe-utility-c.s';
import { WebSocketClientCS } from './services/web-socket-client-c.s';

const services = [
    FEStoreCS,
    AuthCS,
    EventCenterCS,
    ThemeCS,
    MonacoCS,
    NotificationCS,
    GeneralCS,
    ConstantsCS,
    DataProviderCS,
    NavigationCS,
    UtilityCS,
    WebSocketClientCS,
];

@NgModule({
    declarations: [],
    imports: [
        CommonModule,
    ],
    exports: [],
    providers: [...services],
})
export class ServicesCM {
}
