import { NgFor, NgIf, SlicePipe } from '@angular/common';
import { AfterViewInit, ChangeDetectorRef, Component, ElementRef, HostListener, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { InputSwitchModule } from 'primeng/inputswitch';
import { ProgressBarModule } from 'primeng/progressbar';
import { ProgressSpinnerModule } from 'primeng/progressspinner';
import { TooltipModule } from 'primeng/tooltip';
import { Subscription } from 'rxjs';
import { EThemeType } from '../../../../../common/app/enums/EThemeType';
import { ThemeCS } from '../../../../../common/app/services/theme-c.s';
import { allSteps, docsUrl, isDone, isSettled, lengthOf, marksOf, minutesLeft, minutesOf, progressOf, sectionOf, stepsOfPath, videoUrl } from './tour-logic';
import { TourEngineS } from './tour-engine.s';
import { ITourPath, ITourSection, ITourStep } from './tour-types';
import { ITourVideo } from './tour-videos';

/** A ring of the map : one section, inside the ones after it. */
interface ITourOrbit {
    id: string;
    title: string;
    radius: number;
    /** The dash of its arc, on a circle of a length of 100. */
    dash: string;
    done: boolean;
}

/** Room between two rings of the map. */
const ORBIT_GAP = 3.2;
const ORBIT_START = 7;

/**
 * The tour dialog. Left : the map, the sections and the goals. Right : the steps of what is chosen, with a tick on what
 * is done. Each step says what it is about, and offers Do it, Watch and the docs.
 */
@Component({
    selector: 'app-tour-dialog',
    standalone: true,
    imports: [NgIf, NgFor, SlicePipe, FormsModule, InputSwitchModule, ProgressBarModule, ProgressSpinnerModule, TooltipModule],
    templateUrl: './tour-dialog.c.html',
    styleUrls: ['./tour-overlay.scss', './tour-dialog.c.scss'],
})
export class TourDialogC implements OnInit, AfterViewInit, OnDestroy {
    /** What the right side shows : a section, or a goal. */
    chosen?: ITourSection;
    chosenPath?: ITourPath;
    query = '';
    /** The link of the step which was just copied. */
    copied = '';
    /** Start again waits for a yes : of what is on the right (`part`), or of the whole tour (`all`). */
    asking: 'part' | 'all' | '' = '';
    /** Start again is saving. */
    restarting = false;

    @ViewChild('search') search?: ElementRef<HTMLInputElement>;

    docsUrl = docsUrl;
    videoUrl = videoUrl;
    lengthOf = lengthOf;
    minutesOf = minutesOf;

    private changes?: Subscription;
    private opened = false;

    constructor(
        public engine: TourEngineS,
        private themeS: ThemeCS,
        private host: ElementRef<HTMLElement>,
        private cd: ChangeDetectorRef,
    ) {
    }

    ngOnInit(): void {
        this.changes = this.engine.changed.subscribe(() => this.placeOnce());
        this.placeOnce();
    }

    ngAfterViewInit(): void {
        setTimeout(() => this.search?.nativeElement.focus());
    }

    ngOnDestroy(): void {
        this.changes?.unsubscribe();
    }

    /** Once the facts are read : the step asked for, else the section of the next step. */
    private placeOnce(): void {
        if (this.opened || !this.engine.sections.length || this.engine.loading) {
            if (!this.chosen && !this.chosenPath) this.chosen = this.engine.sections[0];
            return;
        }
        this.opened = true;
        const goal = this.engine.path;
        const wanted = this.engine.focusStep || this.engine.next?.id;
        if (goal && !this.engine.focusStep) {
            this.choosePath(goal);
        } else {
            this.chosen = sectionOf(wanted, this.engine.sections) || this.engine.sections[0];
        }
        if (this.engine.focusStep) setTimeout(() => this.reveal(this.engine.focusStep));
    }

    private reveal(id: string): void {
        this.host.nativeElement.querySelector(`[data-step="${id}"]`)?.scrollIntoView({ block: 'center' });
    }

    /** The steps on the right. */
    get steps(): ITourStep[] {
        if (this.query.trim()) return this.engine.search(this.query);
        if (this.chosenPath) return stepsOfPath(this.chosenPath, this.engine.sections);
        return this.chosen?.steps || [];
    }

    get heading(): { title: string; sub: string; icon: string } {
        if (this.query.trim()) {
            return {
                title: 'Found in the tour',
                sub: `Steps about “${this.query.trim()}”.`,
                icon: 'fas fa-search',
            };
        }
        return this.chosenPath || this.chosen || {
            title: '',
            sub: '',
            icon: '',
        };
    }

    get progress(): { done: number; total: number; percent: number } {
        return progressOf(this.steps, this.engine.tourS.state);
    }

    get minutes(): number {
        return minutesLeft(this.steps, this.engine.tourS.state);
    }

    get whole(): { done: number; total: number; percent: number } {
        return progressOf(this.engine.sections.reduce((all, section) => all.concat(section.steps), <ITourStep[]>[]), this.engine.tourS.state);
    }

    /** The map : the small circle in the middle, each section a ring around it. */
    get orbits(): ITourOrbit[] {
        return this.engine.sections.map((section, at) => {
            const progress = progressOf(section.steps, this.engine.tourS.state);
            return {
                id: section.id,
                title: section.title,
                radius: ORBIT_START + at * ORBIT_GAP,
                dash: `${progress.percent} 100`,
                done: progress.done === progress.total,
            };
        });
    }

    choose(section: ITourSection): void {
        this.chosen = section;
        this.chosenPath = undefined;
        this.query = '';
        if (this.asking === 'part') this.asking = '';
    }

    choosePath(path: ITourPath): void {
        this.chosenPath = path;
        this.chosen = undefined;
        this.query = '';
        if (this.asking === 'part') this.asking = '';
    }

    /** What the right side is called, for Start again : a section, or a goal. */
    get partWord(): string {
        return this.chosenPath ? 'goal' : 'section';
    }

    /** The ticks Start again takes away : of what is on the right, or of the whole tour. */
    get partMarks(): number {
        return marksOf(this.steps, this.engine.tourS.state);
    }

    get allMarks(): number {
        return marksOf(allSteps(this.engine.sections), this.engine.tourS.state);
    }

    /** Start again asks first : the ticks go. */
    askStartAgain(what: 'part' | 'all'): void {
        this.asking = this.asking === what ? '' : what;
        // The keyboard goes to the yes : Enter starts again, Escape takes the question back.
        if (this.asking) setTimeout(() => this.host.nativeElement.querySelector<HTMLButtonElement>('.tour-again__yes')?.focus());
    }

    /** The yes : the ticks go, and the first step opens in the coach. */
    async startAgain(): Promise<void> {
        const what = this.asking;
        if (!what || this.restarting) return;
        this.restarting = true;
        try {
            if (what === 'all') await this.engine.startAllAgain();
            else await this.engine.startAgain(this.steps);
        } finally {
            this.restarting = false;
            this.asking = '';
        }
    }

    /** A goal is what the tour suggests from now on. */
    goFor(path: ITourPath): void {
        const same = this.engine.tourS.state.goal === path.id;
        this.engine.setGoal(same ? null : path.id).then();
    }

    sectionProgress(section: ITourSection) {
        return progressOf(section.steps, this.engine.tourS.state);
    }

    pathProgress(path: ITourPath) {
        return progressOf(stepsOfPath(path, this.engine.sections), this.engine.tourS.state);
    }

    isDone(step: ITourStep): boolean {
        return isDone(step, this.engine.tourS.state);
    }

    isSkipped(step: ITourStep): boolean {
        return isSettled(step, this.engine.tourS.state) && !this.isDone(step);
    }

    isNext(step: ITourStep): boolean {
        return this.engine.next?.id === step.id;
    }

    /** The videos of a step, with their lengths. */
    videos(step: ITourStep): ITourVideo[] {
        return (step.videos || []).map((slug) => this.engine.videoOf(slug)).filter((video): video is ITourVideo => !!video);
    }

    trackBySlug(_: number, video: ITourVideo): string {
        return video.slug;
    }

    /** A step of a goal or a search says which section it is from. */
    fromSection(step: ITourStep): string {
        return this.chosen && !this.query.trim() ? '' : sectionOf(step.id, this.engine.sections)?.title || '';
    }

    get docsLogo(): string {
        return this.themeS.theme.value === EThemeType.LIGHT ? 'assets/brand/logo_docs-light.svg' : 'assets/brand/logo_docs.svg';
    }

    /** A link to a step, for a teammate : it opens the dialog there. */
    async copyLink(step: ITourStep): Promise<void> {
        const url = `${window.location.origin}/dashboard/welcome?tour=${step.id}`;
        try {
            await navigator.clipboard.writeText(url);
            this.copied = step.id;
            setTimeout(() => {
                this.copied = '';
                this.cd.markForCheck();
            }, 1800);
        } catch (e) {
            console.log(e);
        }
    }

    trackByIndex(at: number): number {
        return at;
    }

    trackById(_: number, item: { id: string }): string {
        return item.id;
    }

    /** Escape takes back a question of Start again first, then closes the dialog. */
    @HostListener('document:keydown.escape')
    onEscape(): void {
        if (this.asking) {
            this.asking = '';
            return;
        }
        this.engine.closeDialog();
    }
}
