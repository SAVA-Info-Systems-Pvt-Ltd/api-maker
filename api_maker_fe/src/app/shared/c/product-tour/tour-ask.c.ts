import { Component } from '@angular/core';
import { TourEngineS } from './tour-engine.s';

/** The first question : once, at the first sign in of a new account. */
@Component({
    selector: 'app-tour-ask',
    standalone: true,
    templateUrl: './tour-ask.c.html',
    styleUrls: ['./tour-overlay.scss'],
})
export class TourAskC {
    constructor(public engine: TourEngineS) {
    }
}
