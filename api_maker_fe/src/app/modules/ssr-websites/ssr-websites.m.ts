import { NgModule } from '@angular/core';
import { RouterModule, Routes } from '@angular/router';
import { AdminOrDevOrRootG } from '../../guards/adminOrDevOrRoot.g';
import { AppSharedM } from '../../shared/app-shared.m';
import { SsrCompressC } from './ssr-compress/ssr-compress.c';
import { SsrFilesC } from './ssr-files/ssr-files.c';
import { SsrLibrariesC } from './ssr-libraries/ssr-libraries.c';
import { SsrListC } from './ssr-list/ssr-list.c';
import { SsrNewWebsiteC } from './ssr-new-website/ssr-new-website.c';
import { SsrWorkspaceC } from './ssr-workspace/ssr-workspace.c';

/**
 * SSR Websites : websites written in TSX, rendered by the server at `/ssr/<apiPath>/<name>/...`.
 *
 * - `list` : the websites of the account, and a new one from a template.
 * - `website/:id` : the files of a website (`SsrFilesC`), the editor, the preview, its libraries, its routes and its
 *   settings ; the images of a folder made smaller (`SsrCompressC`), the history git has of a file.
 */
const routes: Routes = [
    { path: '', redirectTo: 'list', pathMatch: 'full' },
    { path: 'list', component: SsrListC, canActivate: [AdminOrDevOrRootG] },
    { path: 'website/:id', component: SsrWorkspaceC, canActivate: [AdminOrDevOrRootG] },
];

const components = [
    SsrListC,
    SsrNewWebsiteC,
    SsrWorkspaceC,
    SsrFilesC,
    SsrLibrariesC,
    SsrCompressC,
];

@NgModule({
    imports: [
        RouterModule.forChild(routes),
        AppSharedM,
    ],
    declarations: [...components],
    providers: [AdminOrDevOrRootG],
})
export class SsrWebsitesM {
}
