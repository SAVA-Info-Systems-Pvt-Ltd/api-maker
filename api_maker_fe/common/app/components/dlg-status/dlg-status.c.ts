import { Component, Input } from '@angular/core';
import { AbstractControl, FormGroup } from '@angular/forms';
import { EFormMode } from '../../enums/EFormMode';

interface IDlgStatus {
    tone: 'idle' | 'todo' | 'bad' | 'ok' | 'dirty';
    icon: string;
    text: string;
}

/**
 * Footer line of a form dialog, left of its buttons : says why Save can not be pressed, or what pressing it does.
 *
 *     <app-dlg-status [form]="form" [mode]="data.mode" [labels]="{ name: 'Name', username: 'Username' }"></app-dlg-status>
 *
 * `labels` names the controls, in the order they are listed when something is missing.
 * `missing` adds what the dialog only checks when it saves (one of two fields, a list which must not be empty).
 * `problem` is what the server found wrong while the dialog was filled (a dialog which asks it as it goes) : Save waits
 * for it, so it is said in place of "Ready to save".
 * `track` is switched off by a dialog which holds more than its form (a code editor) : it can not say "No changes".
 */
@Component({
    selector: 'app-dlg-status',
    host: { class: 'dlg-status' }, // modals.scss pushes it to the left end of the footer
    template: `
        <span *ngIf="status() as s" class="dlg-foot" role="status" [ngClass]="'dlg-foot--' + s.tone">
            <i class="fas fa-fw" [ngClass]="s.icon"></i> <span>{{ s.text }}</span>
        </span>
    `,
})
export class DlgStatusC {
    @Input() form: FormGroup;
    @Input() mode: EFormMode;
    @Input() labels: { [controlName: string]: string } = {};
    @Input() missing: string[] = [];
    @Input() problem = '';
    @Input() track = true;

    private last: IDlgStatus;

    /** The same object as long as nothing changed, so the view is not rebuilt on every check. */
    status(): IDlgStatus {
        const next = this.read();
        if (!next || !this.last || this.last.tone !== next.tone || this.last.text !== next.text) this.last = next;
        return this.last;
    }

    private read(): IDlgStatus {
        if (!this.form) return undefined;

        if (this.mode === EFormMode.VIEW) {
            return {
                tone: 'idle',
                icon: 'fa-lock',
                text: 'Read only',
            };
        }

        if (this.form.invalid) {
            const invalid = Object.keys(this.form.controls).filter(name => this.form.controls[name].invalid);
            // A control without a label is not on screen (it is filled from another one) : it is not named.
            const onlyMissing = invalid.every(name => this.isOnlyMissing(this.form.controls[name]));
            const names = this.labelsOf(invalid).concat(onlyMissing ? this.missing || [] : []).join(', ');
            if (onlyMissing) {
                return {
                    tone: 'todo',
                    icon: 'fa-pen',
                    text: names ? 'Fill in : ' + names : 'Something is missing',
                };
            }
            return {
                tone: 'bad',
                icon: 'fa-exclamation-circle',
                text: names ? 'Check : ' + names : 'Something is not valid',
            };
        }

        if (this.problem) {
            return {
                tone: 'bad',
                icon: 'fa-exclamation-circle',
                text: this.problem,
            };
        }

        if (this.missing?.length) {
            return {
                tone: 'todo',
                icon: 'fa-pen',
                text: 'Fill in : ' + this.missing.join(', '),
            };
        }

        if (!this.track) return undefined;

        if (this.mode === EFormMode.ADD) {
            return {
                tone: 'ok',
                icon: 'fa-check',
                text: 'Ready to save',
            };
        }
        if (this.form.dirty) {
            return {
                tone: 'dirty',
                icon: 'fa-pen',
                text: 'Not saved yet',
            };
        }
        return {
            tone: 'idle',
            icon: 'fa-check',
            text: 'No changes',
        };
    }

    /** A control which is only empty is not a mistake yet. */
    private isOnlyMissing(control: AbstractControl): boolean {
        const errors = Object.keys(control.errors || {});
        return errors.length === 1 && errors[0] === 'required';
    }

    /** The labels of these controls, in the order `labels` gives them. */
    private labelsOf(controlNames: string[]): string[] {
        const labels = this.labels || {};
        return Object.keys(labels).filter(name => controlNames.includes(name) && labels[name]).map(name => labels[name]);
    }
}
