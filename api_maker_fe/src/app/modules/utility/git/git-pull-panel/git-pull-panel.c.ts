import { AfterViewChecked, ChangeDetectorRef, Component, ElementRef, EventEmitter, NgZone, OnDestroy, Output, ViewChild } from '@angular/core';
import { GeneralCS } from '../../../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../../../common/app/services/notification-c.s';
import { GitPullS, IGitPullLogLine, IGitPullStep } from '../services/git-pull.s';

/**
 * The live view of the pull GitPullS is running : its headline and clock, the stages on the server, the log, and the
 * outcome. Everything it shows is state of the service ; what lives here is the scroll of the log.
 */
@Component({
    selector: 'app-git-pull-panel',
    templateUrl: './git-pull-panel.c.html',
    styleUrls: ['./git-pull-panel.c.scss'],
})
export class GitPullPanelC implements AfterViewChecked, OnDestroy {
    /** The "Sync errors" button of a failed pull : the page owns the viewer they open in. */
    @Output() viewSyncErrors = new EventEmitter<void>();

    @ViewChild('logView') logViewRef: ElementRef<HTMLDivElement>;

    private readonly BOTTOM_THRESHOLD_PX = 24;
    private scrollHandler: any;
    private scrollEl: HTMLDivElement;
    private ignoreScrollUntil = 0;
    private isDestroyed = false;

    constructor(
        public pull: GitPullS,
        private generalS: GeneralCS,
        private ns: NotificationCS,
        private cd: ChangeDetectorRef,
        private zone: NgZone,
    ) {
    }

    /**
     * Tailing is done here rather than where the lines are appended : at append time the rows are still
     * only an array, and `scrollHeight` would be measured against the DOM as it was before them.
     */
    ngAfterViewChecked(): void {
        const el = this.logViewRef?.nativeElement;
        if (el && el !== this.scrollEl) this.attachScrollListener(el);
        if (this.pull.scrollPending) {
            this.pull.scrollPending = false;
            this.scrollToBottom(false);
        }
    }

    trackLogLine(index: number, line: IGitPullLogLine): number {
        return line.id;
    }

    trackStep(index: number, step: IGitPullStep): string {
        return `${index}:${step.stage}`;
    }

    async copyLog() {
        if (await this.generalS.copyToClipboard(this.pull.logAsText())) this.ns.showSuccess('Pull log copied to the clipboard.');
        else this.ns.showWarning('The browser did not allow the log to be copied.');
    }

    toggleFollow() {
        this.pull.follow = !this.pull.follow;
        if (this.pull.follow) this.jumpToLatest();
    }

    jumpToLatest() {
        this.pull.follow = true;
        this.pull.unseenLines = 0;
        this.scrollToBottom(true);
    }

    /**
     * The scroll listener lives outside Angular : a single drag fires scroll dozens of times, and each
     * one would otherwise run change detection over the whole page. It re-enters the zone only on the
     * rare tick where the answer to "is the view at the bottom?" actually changed.
     */
    private attachScrollListener(el: HTMLDivElement) {
        this.detachScrollListener();
        this.scrollEl = el;
        this.scrollHandler = () => {
            if (Date.now() < this.ignoreScrollUntil) return; // mid animation, not the user.
            const atBottom = el.scrollHeight - el.scrollTop - el.clientHeight <= this.BOTTOM_THRESHOLD_PX;
            if (atBottom === this.pull.follow) return;

            this.zone.run(() => {
                this.pull.follow = atBottom;
                if (atBottom) this.pull.unseenLines = 0;
                if (!this.isDestroyed) this.cd.markForCheck();
            });
        };
        this.zone.runOutsideAngular(() => el.addEventListener('scroll', this.scrollHandler, { passive: true }));
    }

    private detachScrollListener() {
        if (this.scrollEl && this.scrollHandler) this.scrollEl.removeEventListener('scroll', this.scrollHandler);
        this.scrollEl = undefined;
        this.scrollHandler = undefined;
    }

    /**
     * @param smooth Animate it. Right for a deliberate jump, wrong for tailing a live stream : a smooth
     * scroll takes longer than the gap between bursts, so it would never actually arrive.
     */
    private scrollToBottom(smooth: boolean) {
        const el = this.logViewRef?.nativeElement;
        if (!el) return;
        if (smooth && el.scrollTo) {
            this.ignoreScrollUntil = Date.now() + 900; // longer than the animation, short enough not to feel stuck.
            el.scrollTo({
                top: el.scrollHeight,
                behavior: 'smooth',
            });
        } else {
            el.scrollTop = el.scrollHeight;
        }
    }

    ngOnDestroy(): void {
        this.isDestroyed = true;
        this.detachScrollListener();
    }
}
