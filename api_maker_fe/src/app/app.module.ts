import { HTTP_INTERCEPTORS, HttpClientModule } from '@angular/common/http';
import { APP_INITIALIZER, NgModule } from '@angular/core';
import { BrowserModule } from '@angular/platform-browser';
import { BrowserAnimationsModule } from '@angular/platform-browser/animations';
import { ConfirmationService, MessageService } from 'primeng/api';
import { ELocalStorage } from '../../common/app/enums/ELocalStorage';
import { EThemeType } from '../../common/app/enums/EThemeType';
import { JWTInterceptor } from '../../common/app/interceptor/http-jwt.interceptor';
import { SecureChannelInterceptor } from '../../common/app/interceptor/secure-channel.interceptor';
import { ServicesCM } from '../../common/app/services-c.m';
import { AuthCS } from '../../common/app/services/auth-c.s';
import { ThemeCS } from '../../common/app/services/theme-c.s';
import { AppRoutingM } from './app-routing.m';
import { AppC } from './app.c';
import { AdminG } from './guards/admin.g';
import { LoginG } from './guards/login.g';
import { RootG } from './guards/root.g';
import { IUser } from './interfaces/shared/models/IUser';
import { DataProviderS } from './services/data-provider.s';
import { AdminDashboardsS } from './services/models/admin-dashboards.s';
import { AmEventS } from './services/models/am-event.s';
import { ApiUserS } from './services/models/api-user.s';
import { CollectionHooksS } from './services/models/collection-hooks-s';
import { DatabaseHooksS } from './services/models/database-hooks-s';
import { DatabasesMigrationS } from './services/models/databases-migration.s';
import { EngineHooksS } from './services/models/engine-hooks.s';
import { FunctionS } from './services/models/function.s';
import { GroupS } from './services/models/group.s';
import { InstanceApiHooksS } from './services/models/instance-api-hooks-s';
import { InstanceApiSettingsS } from './services/models/instance-api-settings-s';
import { InstanceHooksS } from './services/models/instance-hooks-s';
import { InstanceS } from './services/models/instance.s';
import { LogS } from './services/models/log.s';
import { LogProfileS } from './services/models/logProfile.s';
import { ProcessInitializersS } from './services/models/process-initializers.s';
import { SchedulerS } from './services/models/scheduler.s';
import { SchemaS } from './services/models/schema.s';
import { SecretS } from './services/models/secret.s';
import { SystemApiHooksS } from './services/models/system-api-hooks-s';
import { SystemApiSettingsS } from './services/models/system-api-settings-s';
import { UserS } from './services/models/user.s';
import { WebSocketEventsS } from './services/models/web-socket-events.s';
import { ApiS } from './services/utils/api.s';
import { AuthS } from './services/utils/auth.s';
import { ConstantsS } from './services/utils/constants.s';
import { EventCenterS } from './services/utils/event-center.s';
import { GitS } from './services/utils/git.s';
import { MoveS } from './services/utils/move.s';
import { NavigationS } from './services/utils/navigation.s';
import { AppSharedM } from './shared/app-shared.m';
import { LocalClientSyncTokenS } from './services/models/local-client-sync-token-s';
import { LocalClientSyncUtilsS } from './services/utils/local-client-sync-utils.s';
import { IndexCreateLogsS } from './services/models/index-create-logs.s';
import { AdminOrDevOrRootG } from './guards/adminOrDevOrRoot.g';
import { AdminOrRootG } from './guards/adminOrRoot.g';

declare let hide_loading: Function;

const services = [
    ConstantsS,
    DataProviderS,
    AuthS,
    NavigationS,
    EventCenterS,
    ApiS,
    LocalClientSyncUtilsS,
    MoveS,
    GitS,

    // models
    GroupS,
    InstanceS,
    SchemaS,
    UserS,
    ApiUserS,
    SecretS,
    FunctionS,
    AmEventS,
    InstanceApiSettingsS,
    SystemApiSettingsS,
    SystemApiHooksS,
    SchedulerS,
    LogS,
    LogProfileS,
    IndexCreateLogsS,
    DatabasesMigrationS,
    ProcessInitializersS,
    AdminDashboardsS,
    WebSocketEventsS,
    InstanceApiHooksS,
    InstanceHooksS,
    DatabaseHooksS,
    CollectionHooksS,
    EngineHooksS,
    LocalClientSyncTokenS,

    // PrimeNG services
    ConfirmationService,
    MessageService,

    // Guards
    RootG,
    AdminG,
    LoginG,
    AdminOrDevOrRootG,
    AdminOrRootG,
];

@NgModule({
    declarations: [
        AppC,
    ],
    imports: [
        // Angular Modules
        BrowserModule,
        BrowserAnimationsModule,
        HttpClientModule,
        ServicesCM,

        AppSharedM,
        AppRoutingM,
    ],
    providers: [
        {
            provide: APP_INITIALIZER,
            useFactory: setUserFromLocalStorage,
            deps: [AuthCS, UserS, JWTInterceptor],
            multi: true,
        },
        {
            provide: HTTP_INTERCEPTORS,
            useClass: JWTInterceptor,
            multi: true,
        },
        { // the last one : every request for the backend goes inside the encrypted channel, with the headers of the others.
            provide: HTTP_INTERCEPTORS,
            useClass: SecureChannelInterceptor,
            multi: true,
        },
        {
            provide: APP_INITIALIZER,
            useFactory: setTheme,
            deps: [ThemeCS],
            multi: true,
        },
        {
            provide: APP_INITIALIZER,
            useFactory: userSettingsFactory,
            deps: [AuthCS, UserS],
            multi: true,
        },
        ...services,
        // { // without this tooltips are working.
        //     provide: TooltipSettings,
        //     deps: [AuthCS],
        //     useFactory: (dataS: AuthCS): TooltipSettings => ({
        //         showOn: dataS.gSettings && dataS.gSettings.showTooltips ? 'hover' : 'none',
        //         closeTitle: '',
        //     })
        // }
    ],
    bootstrap: [AppC],
})
export class AppModule {
}

export function setUserFromLocalStorage(authCS: AuthCS<IUser>, userS: UserS, interceptor: JWTInterceptor) {
    return () => { // return function which returns promise.
        return new Promise<void>(async (resolve) => {
            try {
                const localStorageUser = authCS.getUserFromLocalStorage();
                if (localStorageUser) {
                    authCS.gUser = localStorageUser;
                    authCS.setAccessToken(authCS.gUser.accessToken);
                    authCS.setRefreshToken(authCS.gUser.refreshToken);
                }
                authCS.refreshTokenFun = userS.refreshToken.bind(userS);
                authCS.signOutFun = userS.signOut.bind(userS);
            } catch (e) {
                console.log(e);
            }
            resolve();
        });
    };
}

// Application will load after completion of this function call.
export function userSettingsFactory(authCS: AuthCS<IUser>, userS: UserS) {
    return () => { // return function which returns promise.
        return new Promise<void>(async (resolve) => {
            const gUser = authCS.gUser;
            if (!gUser) resolve();
            else {
                await userS.loadSettings();
                resolve();
            }
            hide_loading();
        });
    };
}

export function setTheme(themeCS: ThemeCS) {
    return () => { // return function which returns promise.
        return new Promise<void>(async (resolve) => {
            const userTheme = <any>localStorage.getItem(ELocalStorage.THEME) || EThemeType.DARK;
            await themeCS.setTheme(userTheme);
            resolve();
        });
    };
}
