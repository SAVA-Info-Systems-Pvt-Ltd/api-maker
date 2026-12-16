import { NgModule } from '@angular/core';
import { RouterModule, Routes } from '@angular/router';
import { AdminOrDevOrRootG } from '../../../guards/adminOrDevOrRoot.g';
import { AppSharedM } from '../../../shared/app-shared.m';
import { ActiveSessionsC } from './active-sessions-c/active-sessions.c';

/**
 * Active Sessions (`/accounts/active-sessions`), from the menu of the name of the person : every person of the panel
 * sees where they are signed in, an admin also its developers, the root user every person.
 */
const routes: Routes = [
    { path: '', component: ActiveSessionsC, canActivate: [AdminOrDevOrRootG] },
];

@NgModule({
    imports: [RouterModule.forChild(routes), AppSharedM],
    declarations: [ActiveSessionsC],
})
export class ActiveSessionsM {
}
