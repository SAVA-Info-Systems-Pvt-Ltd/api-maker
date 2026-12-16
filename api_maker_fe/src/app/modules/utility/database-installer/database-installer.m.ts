import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AdminOrRootG } from 'src/app/guards/adminOrRoot.g';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { DatabaseInstallerC } from './database-installer-c/database-installer.c';

const routes = [
    {
        path: 'main',
        component: DatabaseInstallerC,
        canActivate: [AdminOrRootG],
    },
];

/** Database Installer : MongoDB, PostgreSQL, MySQL and MariaDB in Docker on a server, with their instances, in one click. */
@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
    ],
    declarations: [DatabaseInstallerC],
})
export class DatabaseInstallerM {
}
