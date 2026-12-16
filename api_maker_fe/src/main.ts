import { ApplicationRef, enableProdMode } from '@angular/core';
import { platformBrowserDynamic } from '@angular/platform-browser-dynamic';
import { enableDebugTools } from '@angular/platform-browser';

import { AppModule } from './app/app.module';
import { drawKeptAppearance } from './app/shared/appearance/appearance-dom';
import { letOverlaysKeepFocus } from './app/shared/modal-focus';
import { keepTooltipsWhole, keepTooltipTextOnPage } from './app/shared/tooltip-placement';
import { drawTitlesAsTooltips } from './app/shared/title-tooltips';
import { environment } from './environments/environment';

if (environment.production) {
    enableProdMode();
}

// The colours, font and text size of the person, as this browser kept them : no page shows the brand's colours first.
drawKeptAppearance();
keepTooltipsWhole();
keepTooltipTextOnPage();
// A `title` shows as the tooltip of the top bar too, not as the grey box of the browser.
drawTitlesAsTooltips();
// The search of a dropdown inside a dialog can be typed into.
letOverlaysKeepFocus();

platformBrowserDynamic().bootstrapModule(AppModule).then((module) => {
    const applicationRef = module.injector.get(ApplicationRef);
    const appComponent = applicationRef.components[0];
    enableDebugTools(appComponent);
}).catch(err => console.error(err));
