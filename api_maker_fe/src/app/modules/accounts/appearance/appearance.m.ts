import { NgModule } from '@angular/core';
import { RouterModule, Routes } from '@angular/router';
import { AdminOrDevOrRootG } from '../../../guards/adminOrDevOrRoot.g';
import { AppSharedM } from '../../../shared/app-shared.m';
import { AppearanceC } from './appearance-c/appearance.c';
import { FontPreviewD } from './font-preview.directive';
import { AppearancePreviewC } from './preview-c/appearance-preview.c';

/**
 * Appearance (`/accounts/appearance`), from the menu of the name of the person : every person of the panel chooses how
 * the panel looks for them, light or dark, the palette, flat colours, the font, its weight and the size of the text, and
 * the font of the code editors.
 */
const routes: Routes = [
    { path: '', component: AppearanceC, canActivate: [AdminOrDevOrRootG] },
];

@NgModule({
    imports: [RouterModule.forChild(routes), AppSharedM],
    declarations: [AppearanceC, AppearancePreviewC, FontPreviewD],
})
export class AppearanceM {
}
