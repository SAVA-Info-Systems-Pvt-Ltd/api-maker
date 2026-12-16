import { Injectable } from '@angular/core';
import { Subject } from 'rxjs';

/** A request of the panel which succeeded. */
export interface IPanelCall {
    method: string;
    url: string;
}

/**
 * The requests of the panel which succeeded, for a part of the panel which waits for one (a step of the product tour
 * finishes when its call worked). Quiet until something listens : the panel does no work for it otherwise.
 */
@Injectable({ providedIn: 'root' })
export class PanelCallsCS {
    listening = false;
    called = new Subject<IPanelCall>();
}
