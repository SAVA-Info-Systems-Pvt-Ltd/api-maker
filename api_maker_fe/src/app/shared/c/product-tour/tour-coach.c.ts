import { NgFor, NgIf } from '@angular/common';
import { AfterViewInit, ChangeDetectorRef, Component, ElementRef, NgZone, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { DropdownModule } from 'primeng/dropdown';
import { TooltipModule } from 'primeng/tooltip';
import { Subscription } from 'rxjs';
import { TourCleanCardC } from './tour-clean-card.c';
import { TourCurlCardC } from './tour-curl-card.c';
import { TourDataCardC } from './tour-data-card.c';
import { boxOf, calmMotion, ITourBox, seenElement } from './tour-dom';
import { TourEngineS } from './tour-engine.s';
import { docsUrl, isTourPick, lengthOf, videoUrl } from './tour-logic';
import { ITourPick, ITourSpot } from './tour-types';

/** How often the coach looks for its control : a page draws it when it likes, and a dialog can move it. */
const LOOK_EVERY_MS = 300;
/** How long the hand of Show me takes to reach the control. */
const HAND_MS = 900;
/** Room around a marked control. */
const RING_ROOM = 5;
/** Room the coach keeps from a control : closer, it moves to the other side. */
const DODGE_ROOM = 24;

/**
 * The coach : a small card docked at the bottom right while a step runs, with what to do, one short line per action, and
 * Next. A ring marks the control of the line. The dim layer lets every click through, so the person always clicks the
 * real page and is never trapped. When a control is not there yet the coach says what to open first.
 */
@Component({
    selector: 'app-tour-coach',
    standalone: true,
    imports: [NgIf, NgFor, FormsModule, DropdownModule, TooltipModule, TourCleanCardC, TourCurlCardC, TourDataCardC],
    templateUrl: './tour-coach.c.html',
    styleUrls: ['./tour-coach.c.scss'],
})
export class TourCoachC implements OnInit, AfterViewInit, OnDestroy {
    /** The control of the line is not on screen. */
    missing = false;
    /** The card moved away from its control. */
    dodged = false;
    /** The card is folded down, out of the way. */
    folded = false;

    @ViewChild('ring') ring?: ElementRef<HTMLElement>;
    @ViewChild('hand') hand?: ElementRef<HTMLElement>;
    @ViewChild('card') card?: ElementRef<HTMLElement>;

    videoUrl = videoUrl;
    docsUrl = docsUrl;
    lengthOf = lengthOf;

    private changes?: Subscription;
    private look?: ReturnType<typeof setInterval>;
    private frame = 0;
    private target?: HTMLElement;
    private handTimer?: ReturnType<typeof setTimeout>;

    constructor(public engine: TourEngineS, private cd: ChangeDetectorRef, private zone: NgZone) {
    }

    ngOnInit(): void {
        this.changes = this.engine.changed.subscribe(() => {
            this.cd.markForCheck();
            this.place();
        });
    }

    ngAfterViewInit(): void {
        this.zone.runOutsideAngular(() => {
            this.look = setInterval(() => this.place(), LOOK_EVERY_MS);
            document.addEventListener('click', this.onClick, true);
            window.addEventListener('scroll', this.onMove, true);
            window.addEventListener('resize', this.onMove);
        });
        // After this drawing : a control missing at once changes what the card says.
        Promise.resolve().then(() => this.place());
    }

    ngOnDestroy(): void {
        this.changes?.unsubscribe();
        clearInterval(this.look);
        clearTimeout(this.handTimer);
        cancelAnimationFrame(this.frame);
        document.removeEventListener('click', this.onClick, true);
        window.removeEventListener('scroll', this.onMove, true);
        window.removeEventListener('resize', this.onMove);
    }

    get run() {
        return this.engine.run;
    }

    /** "2 of 5". */
    get position(): string {
        const section = this.engine.runSection;
        if (!section || !this.run) return '';
        return `${section.steps.findIndex((step) => step.id === this.run.step.id) + 1} of ${section.steps.length}`;
    }

    /** The spot of the line the person is at : on the way to the page, the logo, then the box of the page. */
    get spot(): ITourSpot | undefined {
        const run = this.run;
        if (!run || run.done) return undefined;
        const way = this.engine.wayNow;
        if (run.way && way) {
            return way.at === 0
                ? { at: '[data-tour="hdr-home"]' }
                : {
                    at: `[data-tour-route="${run.way.box.replace(/["\\]/g, '\\$&')}"]`,
                    open: `Clear the search of the dashboard to see the ${run.way.label} box.`,
                };
        }
        if (run.lookOnly) return undefined;
        const spots = run.step.spots || [];
        return spots.find((spot) => spot.line === run.line) || spots.find((spot) => spot.line === undefined);
    }

    /** A card which is the step itself, and answers it : its own buttons, no lines and no Next. */
    get cardAnswers(): boolean {
        const card = this.run?.step.card;
        return card === 'clean-start' || card === 'tour-data';
    }

    /** The coach is wide for a card which lists much. */
    get wide(): boolean {
        return !!this.run && !this.run.done && this.cardAnswers;
    }

    /** The table with a relation the step can use is one of the tour data. */
    get relationIsTour(): boolean {
        return isTourPick(this.run?.relationTable, this.engine.facts);
    }

    /** The word of the main button. */
    get nextWord(): string {
        if (!this.run) return '';
        return this.run.line < this.run.step.doIt.length - 1 ? 'Next' : 'Mark done';
    }

    /** The pick can change : this step uses it, and there is more than one table. */
    get canPick(): boolean {
        const run = this.run;
        return !!run && !run.done && /\{\{|at_collection/.test(run.step.route || '') && this.engine.tables.length > 1;
    }

    get pickValue(): ITourPick | undefined {
        const pick = this.engine.pick;
        return this.engine.tables.find((table) => table.value.table === pick?.table && table.value.instance === pick?.instance)?.value;
    }

    pickChanged(pick: ITourPick): void {
        this.engine.setPick(pick).then();
    }

    /** The next step of the section, for the card of a finished step. */
    get hasNext(): boolean {
        const section = this.engine.runSection;
        return !!section && section.steps[section.steps.length - 1]?.id !== this.run?.step.id;
    }

    /** A click on the control of the line : that line is done. */
    private onClick = (e: MouseEvent): void => {
        const spot = this.spot;
        const target = e.target instanceof Node ? e.target : null;
        // On the way to the page, the page which opens moves the coach on.
        // A line which waits for a call moves on when the call works, not at the click.
        if (!spot || spot.call || !target || this.run.way || !this.target?.contains(target)) return;
        const line = this.run.line;
        // After the page had its click : a dialog it opens is the next line's.
        setTimeout(() => this.zone.run(() => this.engine.lineDone(line)), 60);
    };

    private onMove = (): void => {
        cancelAnimationFrame(this.frame);
        this.frame = requestAnimationFrame(() => this.place());
    };

    /** Finds the control, keeps the ring on it, and moves the card out of its way. */
    private place(): void {
        const tick = this.run?.step.tick;
        if (tick?.kind === 'seen' && !this.run.done && seenElement(tick.seen)) this.zone.run(() => this.engine.seen());

        const spot = this.spot;
        this.target = spot ? seenElement(spot.at) : undefined;
        const box = boxOf(this.target);
        this.moveRing(box);
        const missing = !!spot && !box;
        const dodged = !!box && this.overlapsCard(box);
        if (missing !== this.missing || dodged !== this.dodged) {
            this.zone.run(() => {
                this.missing = missing;
                this.dodged = dodged;
                this.cd.markForCheck();
            });
        }
    }

    private moveRing(box: ITourBox | undefined): void {
        const ring = this.ring?.nativeElement;
        if (!ring) return;
        ring.hidden = !box;
        if (!box) return;
        ring.style.transform = `translate(${box.left - RING_ROOM}px, ${box.top - RING_ROOM}px)`;
        ring.style.width = `${box.width + RING_ROOM * 2}px`;
        ring.style.height = `${box.height + RING_ROOM * 2}px`;
    }

    private overlapsCard(box: ITourBox): boolean {
        const card = this.card?.nativeElement.getBoundingClientRect();
        if (!card) return false;
        // Where the card sits when it is at home : bottom right.
        const left = window.innerWidth - card.width - 20;
        const top = window.innerHeight - card.height - 20;
        return box.left + box.width + DODGE_ROOM > left && box.top + box.height + DODGE_ROOM > top;
    }

    /** Show me : a hand goes from the card to the control and presses it, for the eye only. */
    showMe(): void {
        const hand = this.hand?.nativeElement;
        const card = this.card?.nativeElement.getBoundingClientRect();
        const box = boxOf(this.target);
        if (!hand || !card || !box) return;
        const toX = box.left + box.width / 2;
        const toY = box.top + box.height / 2;
        hand.hidden = false;
        hand.classList.remove('is-pressing');
        if (calmMotion()) {
            hand.style.transition = 'none';
            hand.style.transform = `translate(${toX}px, ${toY}px)`;
        } else {
            hand.style.transition = 'none';
            hand.style.transform = `translate(${card.left + 20}px, ${card.top + 20}px)`;
            // A frame later, so it glides from the card.
            requestAnimationFrame(() => requestAnimationFrame(() => {
                hand.style.transition = `transform ${HAND_MS}ms cubic-bezier(.3, .7, .2, 1)`;
                hand.style.transform = `translate(${toX}px, ${toY}px)`;
            }));
        }
        clearTimeout(this.handTimer);
        this.handTimer = setTimeout(() => {
            hand.classList.add('is-pressing');
            this.handTimer = setTimeout(() => (hand.hidden = true), HAND_MS);
        }, calmMotion() ? 0 : HAND_MS);
    }

    trackByIndex(at: number): number {
        return at;
    }
}
