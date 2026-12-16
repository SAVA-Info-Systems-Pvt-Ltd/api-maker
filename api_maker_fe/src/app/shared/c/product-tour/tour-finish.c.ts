import { NgFor, NgIf } from '@angular/common';
import { Component } from '@angular/core';
import { docsUrl, lengthOf, nextStep, progressOf, sectionOf, videoUrl } from './tour-logic';
import { TourEngineS } from './tour-engine.s';
import { ITourSection, ITourStep } from './tour-types';

/** The pieces of the little burst of a finish card. */
const PIECES = Array.from({ length: 18 }, (_, at) => at);

/** A section is done : one line of what the person now has, and where to go from here. */
@Component({
    selector: 'app-tour-finish',
    standalone: true,
    imports: [NgIf, NgFor],
    templateUrl: './tour-finish.c.html',
    styleUrls: ['./tour-overlay.scss', './tour-finish.c.scss'],
})
export class TourFinishC {
    pieces = PIECES;
    videoUrl = videoUrl;
    docsUrl = docsUrl;
    lengthOf = lengthOf;

    constructor(public engine: TourEngineS) {
    }

    get section(): ITourSection | undefined {
        return this.engine.finished;
    }

    get progress() {
        return progressOf(this.section?.steps || [], this.engine.tourS.state);
    }

    /** What comes next : the first open step. */
    get next(): ITourStep | undefined {
        return nextStep(this.engine.sections, this.engine.tourS.state, this.engine.path);
    }

    get nextSection(): string {
        return sectionOf(this.next?.id, this.engine.sections)?.title || '';
    }

    video() {
        return this.section?.finishVideo ? this.engine.videoOf(this.section.finishVideo) : undefined;
    }

    goOn(): void {
        const next = this.next;
        this.engine.closeFinish();
        if (next) this.engine.start(next).then();
    }

    /** The section once more : its ticks go, and its first step opens. */
    again(): void {
        const section = this.section;
        this.engine.closeFinish();
        if (section) this.engine.startAgain(section.steps).then();
    }

    allSteps(): void {
        this.engine.closeFinish();
        this.engine.openDialog().then();
    }

    trackByIndex(at: number): number {
        return at;
    }
}
