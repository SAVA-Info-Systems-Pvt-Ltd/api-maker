import { Component, Input, OnDestroy, OnInit } from '@angular/core';
import { AbstractControl, FormBuilder, FormGroup, ValidationErrors, Validators } from '@angular/forms';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { GeneralCS } from 'common/app/services/general-c.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { MonacoCS } from 'common/app/services/monaco-c.s';
import { SchedulerS } from 'src/app/services/models/scheduler.s';
import { DataProviderS } from 'src/app/services/data-provider.s';
import { IEventData, IFormDataInstance } from '../../../../../../../common/app/enums/IFormDataInstance';
import { ISubscription } from 'rxjs-compat/Subscription';
import { IIntervalArrProps } from '../../../../../../assets/schema-types/InterfaceProps';
import { IAPIResponse } from '../../../../../../assets/schema-types/types';
import { IIntervalArr, IScheduler_P } from '../../../../../interfaces/shared/models/IScheduler';
import { EFormMode } from '../../../../../../../common/app/enums/EFormMode';
import { EFormAction } from '../../../../../../../common/app/enums/EFormAction';
import { IItemInterface } from '../../../../../interfaces/shared/IItemInterface';
import { ESchedulerInterval } from '../../../../../enums/shared/ESchedulerInterval';
import { AuthCS } from '../../../../../../../common/app/services/auth-c.s';
import { IUser } from '../../../../../interfaces/shared/models/IUser';
import { EventCenterCS } from '../../../../../../../common/app/services/event-center-c.s';

@Component({
    selector: 'app-intervals-add-edit',
    templateUrl: './intervals-add-edit.c.html',
    styles: [`
        /* "Every" prefix + dropdown as one flush input-group (was overlapping).
           Background/border/colour come from the GLOBAL .input-group-text brand theming —
           only layout (flush join with the dropdown) is handled here. */
        .interval-every-group { align-items: stretch; }
        .interval-every-group .input-group-prepend { flex: 0 0 auto; }
        .interval-every-group .input-group-text {
            display: flex; align-items: center;
            border-top-right-radius: 0; border-bottom-right-radius: 0;
            border-right: 0;
        }
        /* p-dropdown is not a .form-control, so make it flex to fill the row width. */
        .interval-every-group p-dropdown { flex: 1 1 auto; min-width: 0; display: block; }
        .interval-every-group ::ng-deep .p-dropdown {
            width: 100%;
            border-top-left-radius: 0 !important;
            border-bottom-left-radius: 0 !important;
        }

        /* ===== Custom CRON guide — brand card (was a plain bordered table) ===== */
        .cron-guide {
            margin-top: 1.1rem;
            border: 1px solid rgba(var(--am-blue-66-rgb), .2);
            border-radius: 10px;
            overflow: hidden;
            background: rgba(var(--am-blue-66-rgb), .04);
        }
        .cron-guide__head {
            display: flex; align-items: center; justify-content: center;
            padding: 0.6rem 1rem;
            font-weight: 700; font-size: 0.95rem; color: var(--am-blue-66);
            background: linear-gradient(90deg, rgba(var(--am-blue-35-rgb), .2) 0%, rgba(var(--am-accent-27-rgb), .12) 100%);
            border-bottom: 1px solid rgba(var(--am-blue-66-rgb), .18);
        }
        .cron-guide__body {
            display: grid;
            grid-template-columns: 1fr;     /* single column — all fields stacked */
            gap: 0.4rem;
            padding: 1rem 1.5rem;
        }
        .cron-field {
            display: flex; align-items: center; justify-content: space-between;
            gap: 0.75rem;
            padding: 0.35rem 0.7rem;
            border-radius: 6px;
            background: rgba(var(--am-slate-05-rgb), .3);
            border: 1px solid rgba(var(--am-blue-66-rgb), .12);
        }
        .cron-field__name { font-size: 0.82rem; color: var(--am-slate-83); font-weight: 600; }
        .cron-field__val {
            font-family: "JetBrains Mono", monospace; font-size: 0.82rem; color: var(--am-green-65);
        }
        .cron-field__note { color: var(--am-slate-59); font-size: 0.74rem; }
        .cron-guide__note {
            display: flex; align-items: flex-start;
            padding: 0.6rem 1rem;
            font-size: 0.78rem; line-height: 1.45; color: var(--am-slate-74);
            border-top: 1px solid rgba(var(--am-blue-66-rgb), .14);
            background: rgba(var(--am-slate-05-rgb), .2);
        }
        .cron-guide__note a { color: var(--am-green-44); }
        .cron-guide__note b { color: var(--am-slate-86); }

        /* ===== Light theme ===== */
        :host-context(html.LIGHT) .cron-guide { border-color: rgba(var(--am-blue-35-rgb), .2); background: rgba(var(--am-blue-35-rgb), .02); }
        :host-context(html.LIGHT) .cron-guide__head { color: var(--am-blue-35); background: var(--am-grad-brand-tint-28); border-bottom-color: rgba(var(--am-blue-35-rgb), .18); }
        :host-context(html.LIGHT) .cron-field { background: var(--am-slate-95); border-color: rgba(var(--am-blue-35-rgb), .14); }
        :host-context(html.LIGHT) .cron-field__name { color: var(--am-slate-21); }
        :host-context(html.LIGHT) .cron-field__val { color: var(--am-green-27); }
        :host-context(html.LIGHT) .cron-field__note { color: var(--am-slate-43); }
        :host-context(html.LIGHT) .cron-guide__note { color: var(--am-slate-43); border-top-color: rgba(var(--am-blue-35-rgb), .14); background: rgba(var(--am-blue-35-rgb), .02); }
        :host-context(html.LIGHT) .cron-guide__note a { color: var(--am-green-27); }
        :host-context(html.LIGHT) .cron-guide__note b { color: var(--am-slate-21); }

        /* ===== Custom CRON input — validation-aware field with status icon ===== */
        .cron-input-wrap { position: relative; display: flex; }
        .cron-input { padding-right: 2rem; letter-spacing: 0.04em; }
        .cron-input__icon {
            position: absolute; top: 50%; right: 0.55rem; transform: translateY(-50%);
            font-size: 0.95rem; pointer-events: none;
        }
        .cron-input-wrap.is-valid .cron-input { border-color: rgba(var(--am-green-44-rgb), .6) !important; }
        .cron-input-wrap.is-valid .cron-input__icon { color: var(--am-green-44); }
        .cron-input-wrap.is-invalid .cron-input { border-color: rgba(var(--am-red-46-rgb), .6) !important; }
        .cron-input-wrap.is-invalid .cron-input__icon { color: var(--am-red-71); }

        .cron-status {
            display: flex; align-items: flex-start; gap: 0.4rem;
            margin-top: 0.4rem; font-size: 0.78rem; line-height: 1.4;
        }
        .cron-status--ok { color: var(--am-green-44); }
        .cron-status--err { color: var(--am-red-71); }

        .cron-legend {
            display: flex; align-items: center; justify-content: space-between;
            gap: 0.75rem; margin-top: 0.45rem;
        }
        .cron-legend__order {
            font-family: "JetBrains Mono", monospace; font-size: 0.7rem; color: var(--am-slate-59);
        }
        .cron-legend__ref { font-size: 0.75rem; color: var(--am-green-44); white-space: nowrap; }

        :host-context(html.LIGHT) .cron-status--ok { color: var(--am-green-27); }
        :host-context(html.LIGHT) .cron-status--err { color: var(--am-red-46); }
        :host-context(html.LIGHT) .cron-input-wrap.is-invalid .cron-input__icon { color: var(--am-red-46); }
        :host-context(html.LIGHT) .cron-input-wrap.is-valid .cron-input__icon { color: var(--am-green-27); }
        :host-context(html.LIGHT) .cron-legend__order { color: var(--am-slate-43); }
        :host-context(html.LIGHT) .cron-legend__ref { color: var(--am-green-27); }
    `],
})
export class IntervalsAddEditC implements OnInit, OnDestroy {
    @Input() data: IFormDataInstance<IIntervalArr>;

    loading = { form: false };
    EFormMode = EFormMode;
    form: FormGroup;
    ESchedulerInterval = ESchedulerInterval;
    subscriptions: ISubscription[] = [];
    intervalList: IItemInterface[] = [];
    timezoneList: IItemInterface[] = [];

    // ── Custom CRON validation state ──
    cronStatus: 'empty' | 'valid' | 'invalid' = 'empty';
    cronMessage = '';
    // The fields as the server reads them (the `cron` package the schedulers fire on), in their order. A first
    // field for the seconds may be left out : it is then 0.
    readonly cronFields = [
        { label: 'Seconds', min: 0, max: 59 },
        { label: 'Minutes', min: 0, max: 59 },
        { label: 'Hours', min: 0, max: 23 },
        { label: 'Day of Month', min: 1, max: 31 },
        { label: 'Months', min: 1, max: 12 },
        // 0 and 7 are both Sunday
        { label: 'Day of Week', min: 0, max: 7 },
    ];
    // What the server takes in place of an expression, and the names it takes in place of numbers.
    readonly cronPresets: Record<string, string> = {
        '@yearly': '0 0 0 1 1 *',
        '@monthly': '0 0 0 1 * *',
        '@weekly': '0 0 0 * * 0',
        '@daily': '0 0 0 * * *',
        '@hourly': '0 0 * * * *',
        '@minutely': '0 * * * * *',
        '@secondly': '* * * * * *',
        '@weekdays': '0 0 0 * * 1-5',
        '@weekends': '0 0 0 * * 0,6',
    };
    readonly cronNames: Record<string, number> = {
        jan: 1, feb: 2, mar: 3, apr: 4, may: 5, jun: 6, jul: 7, aug: 8, sep: 9, oct: 10, nov: 11, dec: 12,
        sun: 0, mon: 1, tue: 2, wed: 3, thu: 4, fri: 5, sat: 6,
    };

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private schedulerS: SchedulerS,
        public generalS: GeneralCS,
        public constantsS: ConstantsS,
        private authCS: AuthCS<IUser>,
        private monacoS: MonacoCS,
        private dataProviderS: DataProviderS,
        private eventCenterCS: EventCenterCS,
    ) {
    }

    ngOnInit(): void {
        this.intervalList = this.dataProviderS.getSchedulerIntervals();
        this.timezoneList = this.buildTimeZoneList(this.dataProviderS.getTimeZones());
        this.createForm();
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            this.form.enable();
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE) {
                this.form.reset();
                this.form.patchValue(this.data.formData);
            } else if (data.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                this.form.patchValue(this.data.formData);
                this.form.reset();
                this.form.disable();
            } else if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
                this.form.reset();
                this.form.get('active').setValue(false);
                // A new interval is read on the clock of the person who adds it, not on the first zone of the list.
                const here = this.browserTimeZone();
                if (here) this.form.get('timeZone').setValue(here);
            }
        }));
    }

    /** The time zone of this browser, when the list knows it. */
    private browserTimeZone(): string {
        try {
            const here = Intl.DateTimeFormat().resolvedOptions().timeZone;
            return this.timezoneList.some(zone => zone.id === here) ? here : undefined;
        } catch {
            return undefined;
        }
    }

    // Decorate each timezone with its current UTC offset and sort the list by that offset
    // (west → east), so the dropdown reads e.g. "Asia/Kolkata (UTC+05:30)" and is ordered.
    // The stored value stays the IANA id (optionValue="id"); only the display `name` changes.
    private buildTimeZoneList(zones: IItemInterface[]): any[] {
        const withOffset = (zones || []).map((z) => {
            const mins = this.getTimeZoneOffsetMinutes(z.id);
            const offset = this.formatOffset(mins);
            return {
                id: z.id,
                data: mins,
                // `name` is used for filtering + selected label; keep zone + offset both searchable.
                name: `${z.id}  (${offset})`,
                // split parts for the custom item template (zone name + offset chip).
                zone: z.id,
                offset,
            };
        });
        // sort by offset, then alphabetically by zone id for ties
        withOffset.sort((a, b) => (a.data - b.data) || a.id.localeCompare(b.id));
        return withOffset;
    }

    // Current UTC offset (in minutes) for an IANA timezone, via Intl. Falls back to 0.
    private getTimeZoneOffsetMinutes(timeZone: string): number {
        try {
            const now = new Date();
            const dtf = new Intl.DateTimeFormat('en-US', {
                timeZone,
                hour12: false,
                year: 'numeric',
                month: '2-digit',
                day: '2-digit',
                hour: '2-digit',
                minute: '2-digit',
                second: '2-digit',
            });
            const parts: any = {};
            for (const p of dtf.formatToParts(now)) parts[p.type] = p.value;
            const h = parts.hour === '24' ? 0 : +parts.hour;
            // local wall-clock in the target zone, interpreted as a UTC instant
            const asUTC = Date.UTC(+parts.year, +parts.month - 1, +parts.day, h, +parts.minute, +parts.second);
            // compare against the real UTC instant (truncate ms to whole seconds on both sides)
            const realUTC = Math.floor(now.getTime() / 1000) * 1000;
            return Math.round((asUTC - realUTC) / 60000);
        } catch {
            return 0;
        }
    }

    private formatOffset(mins: number): string {
        const sign = mins < 0 ? '-' : '+';
        const abs = Math.abs(mins);
        const hh = String(Math.floor(abs / 60)).padStart(2, '0');
        const mm = String(abs % 60).padStart(2, '0');
        return `UTC${sign}${hh}:${mm}`;
    }

    createForm() {
        this.form = this.fb.group(<IIntervalArr>{
            timeZone: <any>[null, [Validators.required]],
            timeInterval: <any>[null, [Validators.required]],
            customInterval: <any>[null, []],
            active: <any>[null, []],
        });
        this.manageValidations();
    }

    showModal() {
        $('#idIntervals').modal('show');
        // A new interval starts active. One which is edited keeps the state it has : it may be switched off on purpose.
        if (this.data.mode === EFormMode.ADD) this.form.get(IIntervalArrProps.active).setValue(true);
    }

    hideModal() {
        $('#idIntervals').modal('hide');
    }

    // Reactive validator: when interval is CUSTOM, the expression must be one the server takes.
    private cronValidator = (control: AbstractControl): ValidationErrors | null => {
        const value = (control.value || '').trim();
        if (!value) return { required: true };
        const err = this.validateCron(value);
        return err ? { cron: err } : null;
    };

    manageValidations() {
        const timeInterval = this.form.get('timeInterval');
        const customInterval = this.form.get('customInterval');
        // eslint-disable-next-line @typescript-eslint/no-shadow
        timeInterval.valueChanges.subscribe((timeInterval: ESchedulerInterval) => {
            if (timeInterval === ESchedulerInterval.CUSTOM) customInterval.setValidators([Validators.required, this.cronValidator]);
            else { customInterval.setValidators([]); this.cronStatus = 'empty'; this.cronMessage = ''; }
            customInterval.updateValueAndValidity();
            this.onCronInput();
        });
    }

    // Live validation as the user types — the rules of the server (no silent clearing).
    onCronInput() {
        const value = (this.form.get('customInterval').value || '').trim();
        if (!value) { this.cronStatus = 'empty'; this.cronMessage = ''; return; }
        const err = this.validateCron(value);
        if (err) { this.cronStatus = 'invalid'; this.cronMessage = err; } else { this.cronStatus = 'valid'; this.cronMessage = 'Valid CRON expression.'; }
    }

    // Validate a CRON string as the server reads it : a preset, or 5 or 6 fields with names of months and days.
    // Returns an error message, or '' if valid.
    private validateCron(expr: string): string {
        let text = expr.trim().toLowerCase();
        if (text.startsWith('@')) {
            if (!this.cronPresets[text]) return `"${text}" is no preset : ${Object.keys(this.cronPresets).join(', ')}.`;
            text = this.cronPresets[text];
        }
        text = text.replace(/[a-z]+/g, word => (word in this.cronNames ? String(this.cronNames[word]) : word));
        const parts = text.split(/\s+/);
        if (parts.length < 5 || parts.length > 6) {
            return `Expected 5 or 6 fields ([sec] min hour day-of-month month day-of-week), got ${parts.length}.`;
        }
        const fields = this.cronFields.slice(6 - parts.length);
        for (let i = 0; i < parts.length; i++) {
            const f = fields[i];
            const tokenErr = this.validateCronField(parts[i], f.min, f.max);
            if (tokenErr) return `${f.label}: ${tokenErr}`;
        }
        return '';
    }

    // Validate one field token: supports  *  a  a-b  */n  a-b/n  and comma lists of those.
    private validateCronField(token: string, min: number, max: number): string {
        if (token === '*') return '';
        for (const part of token.split(',')) {
            if (!part) return `empty value in "${token}".`;
            const [range, stepStr] = part.split('/');
            if (stepStr !== undefined) {
                const step = Number(stepStr);
                if (!Number.isInteger(step) || step <= 0) return `invalid step "/${stepStr}".`;
            }
            if (range === '*') continue;
            if (range.includes('-')) {
                const [a, b] = range.split('-');
                const na = Number(a); const nb = Number(b);
                if (!Number.isInteger(na) || !Number.isInteger(nb)) return `invalid range "${range}".`;
                if (na < min || nb > max || na > nb) return `range "${range}" out of bounds (${min}-${max}).`;
            } else {
                const n = Number(range);
                if (!Number.isInteger(n)) return `"${range}" is not a number.`;
                if (n < min || n > max) return `"${range}" out of bounds (${min}-${max}).`;
            }
        }
        return '';
    }

    async save() {
        const formData: IIntervalArr = this.form.value;
        try {
            if (this.data.mode === EFormMode.ADD) this.eventCenterCS.intervalArr.next(formData);
            else if (this.data.mode === EFormMode.EDIT) {
                const data = Object.assign(this.data.formData, formData);
                this.eventCenterCS.intervalArr.next(data);
            }
            this.data.eventChannel.emit({
                action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
            });
        } catch (e) {
            console.log(e);
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
