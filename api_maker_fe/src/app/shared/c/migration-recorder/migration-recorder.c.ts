import { NgFor, NgIf } from '@angular/common';
import { ChangeDetectorRef, Component, ElementRef, EventEmitter, HostListener, Input, NgZone, OnDestroy, OnInit, Output, ViewChild } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { RouterModule } from '@angular/router';
import { TooltipModule } from 'primeng/tooltip';
import { Subscription } from 'rxjs';
import {
    IRecorderChoice,
    IRecorderScript,
    MigrationRecorderS,
    RECORDED_OPERATION_WORDS,
    scriptNameProblem,
    suggestedScriptName,
    TRecordedOperation,
} from '../../../services/models/migration-recorder.s';

/**
 * "Record in migration script" : where the change a dialog makes goes, so every other server makes it when it deploys
 * the project. A pill says it (a red dot while changes are recorded) ; a click opens the choice : no script, a script
 * of the account, or a new one, named here. The choice is the one of every dialog : it is kept for the account.
 */
@Component({
    selector: 'app-migration-recorder',
    standalone: true,
    imports: [NgIf, NgFor, FormsModule, RouterModule, TooltipModule],
    templateUrl: './migration-recorder.c.html',
    styleUrls: ['./migration-recorder.c.scss'],
})
export class MigrationRecorderC implements OnInit, OnDestroy {
    /** What the dialog makes : the words of the choice, and the name a new script is given. */
    @Input() operation: TRecordedOperation = 'RUN_SCRIPT';
    /** What the change is about (a table, a database) : in the name of a new script. */
    @Input() about = '';
    /** The popover opens above the pill (a footer) or below it (a header). */
    @Input() up = true;
    /** A smaller pill, for the header of a list. */
    @Input() small = false;
    /** The choice changed. */
    @Output() chosen = new EventEmitter<IRecorderChoice>();

    open = false;
    loading = false;
    loadError = '';
    scripts: IRecorderScript[] = [];
    newName = '';
    newLabel = '';
    /** Where the popover is on the window : it is fixed, so no dialog under it scrolls or cuts it. */
    popLeft = 0;
    popTop = 0;
    /** The popover is shown once it is placed : it never shows a frame at the wrong place. */
    placed = false;
    private subscriptions: Subscription[] = [];
    private popResize: ResizeObserver | null = null;
    private popEl: HTMLElement | null = null;

    /** The popover : placed again whenever its height changes (the list read, "New script" opened). */
    @ViewChild('pop') set popRef(ref: ElementRef<HTMLElement> | undefined) {
        const el = ref?.nativeElement || null;
        if (el === this.popEl) return;
        this.popResize?.disconnect();
        this.popResize = null;
        this.popEl = el;
        if (!el) return;
        if (typeof ResizeObserver !== 'undefined') {
            this.popResize = new ResizeObserver(() => this.zone.run(() => this.place()));
            this.popResize.observe(el);
        }
        setTimeout(() => this.place());
    }

    constructor(
        public recorderS: MigrationRecorderS,
        private host: ElementRef<HTMLElement>,
        private cd: ChangeDetectorRef,
        private zone: NgZone,
    ) {
    }

    ngOnInit(): void {
        this.subscriptions.push(this.recorderS.choice$.subscribe(() => this.cd.markForCheck()));
        this.subscriptions.push(this.recorderS.recorded$.subscribe(() => {
            if (this.open) this.load(true).then();
            else this.scripts = [];
        }));
        // The names of the scripts there are, so the suggested name is a free one.
        this.load(false).then();
        // Capture : the scroll of a dialog body does not reach the window.
        document.addEventListener('scroll', this.scrolled, true);
    }

    ngOnDestroy(): void {
        this.subscriptions.forEach(subscription => subscription.unsubscribe());
        this.popResize?.disconnect();
        document.removeEventListener('scroll', this.scrolled, true);
    }

    /**
     * Puts the popover next to the pill : on the side `up` asks for when it fits there, else on the side with more room,
     * and always inside the window. A parent with a transform moves what is fixed : that shift is taken out.
     */
    place() {
        const pop = this.popEl;
        const pill = this.host.nativeElement.querySelector('.mr-pill') as HTMLElement | null;
        if (!this.open || !pop || !pill) return;
        const gap = 8;
        const margin = 8;
        const at = pill.getBoundingClientRect();
        const width = pop.offsetWidth;
        const height = pop.offsetHeight;
        const viewW = window.innerWidth;
        const viewH = window.innerHeight;
        const roomAbove = at.top - gap - margin;
        const roomBelow = viewH - at.bottom - gap - margin;
        const above = this.up ? (height <= roomAbove || roomAbove >= roomBelow) : (height > roomBelow && roomAbove > roomBelow);
        let top = above ? at.top - gap - height : at.bottom + gap;
        top = Math.max(margin, Math.min(top, viewH - height - margin));
        const left = Math.max(margin, Math.min(at.left, viewW - width - margin));
        // Where the fixed box is when asked for (0, 0) : not the corner of the window under a transformed parent.
        const shown = pop.getBoundingClientRect();
        const originX = shown.left - this.popLeft;
        const originY = shown.top - this.popTop;
        const nextLeft = Math.round(left - originX);
        const nextTop = Math.round(top - originY);
        if (nextLeft === this.popLeft && nextTop === this.popTop && this.placed) return;
        this.popLeft = nextLeft;
        this.popTop = nextTop;
        this.placed = true;
        this.cd.detectChanges();
    }

    @HostListener('window:resize')
    resized() {
        if (this.open) this.place();
    }

    /** The dialog (or the page) scrolled under the popover : it follows the pill. A scroll in the popover is its own. */
    private scrolled = (event: Event) => {
        if (!this.open || (this.popEl && this.popEl.contains(event.target as Node))) return;
        this.place();
    };

    get choice(): IRecorderChoice {
        return this.recorderS.choice;
    }

    /** Whether this change is recorded. */
    get on(): boolean {
        return this.choice.mode !== 'off' && !(this.choice.mode === 'script' && this.missing);
    }

    /** The script chosen is no longer there. */
    get missing(): boolean {
        return this.choice.mode === 'script' && this.scripts.length > 0 && !this.scripts.some(script => script.name === this.choice.script);
    }

    /** The id of the script chosen, for the link to it. */
    get chosenScriptId(): string {
        return this.choice.mode === 'script' ? this.scripts.find(script => script.name === this.choice.script)?._id || '' : '';
    }

    get taken(): string[] {
        return this.scripts.map(script => script.name);
    }

    /** The name a new script gets for this change when the person names none. */
    get suggested(): string {
        return suggestedScriptName(this.operation, this.about, this.taken);
    }

    /** The scripts a change can go into first, then the others with why not. */
    get listed(): IRecorderScript[] {
        return [...this.scripts].sort((a, b) => Number(b.canRecord) - Number(a.canRecord) || (a.order || 0) - (b.order || 0));
    }

    get words(): string {
        return RECORDED_OPERATION_WORDS[this.operation]?.label || 'This change';
    }

    /** What the pill says. */
    get label(): string {
        switch (this.choice.mode) {
        case 'off':
            return 'Not recorded';
        case 'script':
            return this.missing ? `${this.choice.script} (removed)` : this.choice.script;
        default:
            return `New script : ${(this.choice.newName || '').trim() || this.suggested}`;
        }
    }

    get tooltip(): string {
        if (this.choice.mode === 'off') return 'This change is made on this server only : choose a migration script so every server makes it.';
        if (this.missing) return `The migration script ${this.choice.script} is not there any more : choose another one.`;
        const script = this.choice.mode === 'script' ? this.choice.script : (this.choice.newName || '').trim() || this.suggested;
        return `${this.words} is recorded into the migration script ${script} : every server which deploys the project makes it once.`;
    }

    get nameProblem(): string {
        if (this.choice.mode !== 'new' || !this.newName.trim()) return '';
        return scriptNameProblem(this.newName, this.taken);
    }

    /** The count of a script, as a list shows it. */
    countOf(script: IRecorderScript): string {
        if (!script.recorder) return 'no change yet';
        return script.changes === 1 ? '1 change' : `${script.changes} changes`;
    }

    async load(fresh: boolean) {
        this.loading = true;
        this.loadError = '';
        try {
            this.scripts = await this.recorderS.scripts(fresh);
        } catch (e) {
            this.loadError = e?.error?.errors?.[0]?.message || 'The migration scripts could not be read.';
        } finally {
            this.loading = false;
            this.cd.markForCheck();
        }
    }

    toggle(event: Event) {
        event.stopPropagation();
        this.open = !this.open;
        if (this.open) {
            this.placed = false;
            this.newName = this.choice.mode === 'new' ? this.choice.newName || '' : '';
            this.newLabel = this.choice.mode === 'new' ? this.choice.newLabel || '' : '';
            this.load(true).then();
        }
    }

    pick(choice: IRecorderChoice) {
        this.recorderS.choice = choice;
        this.chosen.emit(this.recorderS.choice);
        if (choice.mode !== 'new') this.open = false;
        else setTimeout(() => (this.host.nativeElement.querySelector('.mr-new input') as HTMLInputElement)?.focus(), 30);
    }

    pickScript(script: IRecorderScript) {
        if (!script.canRecord) return;
        this.pick({
            mode: 'script',
            script: script.name,
        });
    }

    pickNew() {
        this.pick({
            mode: 'new',
            newName: this.newName,
            newLabel: this.newLabel,
        });
    }

    /** The name or the label of the new script typed : kept with the choice. */
    newTyped() {
        if (this.choice.mode !== 'new') return;
        this.recorderS.choice = {
            mode: 'new',
            newName: this.newName,
            newLabel: this.newLabel,
        };
        this.chosen.emit(this.recorderS.choice);
    }

    close() {
        this.open = false;
    }

    @HostListener('document:click', ['$event'])
    clickedAnywhere(event: MouseEvent) {
        if (this.open && !this.host.nativeElement.contains(event.target as Node)) this.open = false;
    }

    @HostListener('document:keydown.escape', ['$event'])
    escaped(event: KeyboardEvent) {
        if (!this.open) return;
        // The dialog under it stays open : only the choice closes.
        event.stopPropagation();
        this.open = false;
    }
}
