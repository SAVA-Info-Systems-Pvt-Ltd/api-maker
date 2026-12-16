import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { AdminOrDevOrRootG } from 'src/app/guards/adminOrDevOrRoot.g';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { SbGraphqlC } from './sb-graphql-c/sb-graphql.c';
import { SbHomeC } from './sb-home-c/sb-home.c';
import { SbMailC } from './sb-mail-c/sb-mail.c';
import { SbPageC } from './sb-page-c/sb-page.c';
import { SbQueuesC } from './sb-queues-c/sb-queues.c';

/**
 * The Supabase section of the account of a project moved from Supabase : its home (a page of tiles, one per page),
 * the pages Mail, GraphQL and Queues, and the pages which show what the project has. The dashboard shows its one tile to that account only.
 */
const routes = [
    { path: 'home', component: SbHomeC, canActivate: [AdminOrDevOrRootG] },
    { path: 'mail', component: SbMailC, canActivate: [AdminOrDevOrRootG] },
    { path: 'graphql', component: SbGraphqlC, canActivate: [AdminOrDevOrRootG] },
    { path: 'queues', component: SbQueuesC, canActivate: [AdminOrDevOrRootG] },
    { path: ':page', component: SbPageC, canActivate: [AdminOrDevOrRootG] },
    { path: '', redirectTo: 'home', pathMatch: 'full' as const },
];

@NgModule({
    imports: [RouterModule.forChild(routes), AppSharedM],
    declarations: [SbHomeC, SbPageC, SbMailC, SbGraphqlC, SbQueuesC],
    exports: [],
    providers: [],
})
export class SupabaseM {
}
