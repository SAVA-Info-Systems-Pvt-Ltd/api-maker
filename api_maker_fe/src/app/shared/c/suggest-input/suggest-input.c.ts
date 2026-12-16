import { Component, EventEmitter, forwardRef, Input, Output, ViewChild, ViewEncapsulation } from '@angular/core';
import { ControlValueAccessor, FormsModule, NG_VALUE_ACCESSOR } from '@angular/forms';
import { AutoComplete, AutoCompleteModule } from 'primeng/autocomplete';

/**
 * A text input which proposes names (character sets, collations, tables, columns…) and takes any other name too :
 * a PrimeNG AutoComplete with its dropdown button, in place of an `<input list>` and its `<datalist>`, which the
 * browser draws in its own colours. It looks like a `p-dropdown` of the panel : one box, the chevron inside.
 *
 * The list shows the names which hold what is typed ; all of them when the input is empty or holds one of them.
 */
@Component({
    selector: 'app-suggest-input',
    standalone: true,
    imports: [FormsModule, AutoCompleteModule],
    providers: [{
        provide: NG_VALUE_ACCESSOR,
        useExisting: forwardRef(() => SuggestInputC),
        multi: true,
    }],
    encapsulation: ViewEncapsulation.None,
    host: {
        'class': 'am-suggest',
        '[class.am-suggest--mono]': 'mono',
        '[class.am-suggest--invalid]': 'invalid',
        '[class.am-suggest--disabled]': 'disabled',
    },
    template: `
        <p-autoComplete #auto [ngModel]="value" (ngModelChange)="changed($event)" (onSelect)="picked.emit($event)" (onBlur)="touched()"
                        [suggestions]="shown" (completeMethod)="complete($event.query)" [dropdown]="true" [completeOnFocus]="true"
                        [forceSelection]="false" [minLength]="0" [delay]="0" [placeholder]="placeholder" [inputId]="inputId" [disabled]="disabled"
                        [ariaLabel]="ariaLabel" [scrollHeight]="scrollHeight" appendTo="body" autocomplete="off" panelStyleClass="am-suggest-panel"
                        dropdownIcon="fas fa-chevron-down"></p-autoComplete>
    `,
    styles: [`
        .am-suggest { display: block; min-width: 0; }
        .am-suggest .p-autocomplete { display: flex; width: 100%; }

        /* The box : the fill and the hairline of .p-dropdown (primeng-theme-overrides.scss) */
        .am-suggest .p-autocomplete.p-autocomplete-dd {
            border: 1px solid rgba(var(--am-blue-66-rgb), .28);
            border-radius: 4px;
            background-color: var(--am-slate-16);
            background-image: linear-gradient(160deg, var(--am-slate-17) 0%, var(--am-slate-12) 100%);
            transition: border-color .15s, box-shadow .15s;
        }
        .am-suggest .p-autocomplete.p-autocomplete-dd:hover { border-color: rgba(var(--am-blue-66-rgb), .45); }
        .am-suggest .p-autocomplete.p-autocomplete-dd:focus-within {
            border-color: rgba(var(--am-blue-66-rgb), .55);
            box-shadow: 0 0 0 0.2rem rgba(var(--am-blue-66-rgb), .35);
        }
        html.LIGHT .am-suggest .p-autocomplete.p-autocomplete-dd {
            border-color: rgba(var(--am-blue-35-rgb), .25);
            background: var(--am-slate-100);
        }
        html.LIGHT .am-suggest .p-autocomplete.p-autocomplete-dd:focus-within {
            border-color: rgba(var(--am-blue-35-rgb), .7);
            box-shadow: 0 0 0 0.15rem rgba(var(--am-blue-35-rgb), .18);
        }
        .am-suggest--invalid .p-autocomplete.p-autocomplete-dd,
        html.LIGHT .am-suggest--invalid .p-autocomplete.p-autocomplete-dd { border-color: var(--dlg-bad); }

        /* The input : no box of its own, the height of a .form-control-sm */
        .am-suggest .p-autocomplete .p-autocomplete-input.p-inputtext {
            flex: 1 1 auto;
            width: 1%;
            min-width: 0;
            height: calc(1.5em + 0.5rem);
            padding: 0.25rem 0.5rem;
            font-size: 0.875rem;
            line-height: 1.5;
            border: 0 none !important;
            border-radius: 4px 0 0 4px;
            background: transparent !important;
            background-image: none !important;
            box-shadow: none !important;
        }
        .am-suggest--mono .p-autocomplete .p-autocomplete-input.p-inputtext {
            font-family: "JetBrains Mono", SFMono-Regular, Menlo, Monaco, Consolas, monospace;
            font-size: 0.78rem;
            font-variant-ligatures: none;
        }

        /* The chevron : the trigger of .p-dropdown, not a button of its own */
        .am-suggest .p-autocomplete .p-autocomplete-dropdown.p-button {
            flex: 0 0 2rem;
            width: 2rem;
            padding: 0;
            border: 0 none !important;
            border-radius: 0 4px 4px 0;
            background: transparent !important;
            box-shadow: none !important;
            color: var(--am-slate-59) !important;
        }
        .am-suggest .p-autocomplete .p-autocomplete-dropdown.p-button:hover { color: var(--am-slate-86) !important; }
        .am-suggest .p-autocomplete .p-autocomplete-dropdown > .fas { font-size: 0.7rem; }
        html.LIGHT .am-suggest .p-autocomplete .p-autocomplete-dropdown.p-button { color: var(--am-slate-43) !important; }
        html.LIGHT .am-suggest .p-autocomplete .p-autocomplete-dropdown.p-button:hover { color: var(--am-slate-21) !important; }

        .am-suggest--disabled .p-autocomplete.p-autocomplete-dd { opacity: 0.6; }

        /* The list : the size of the items of .p-dropdown-panel */
        .am-suggest-panel .p-autocomplete-items .p-autocomplete-item { padding: 0.3rem 0.85rem; font-size: 0.85rem; }
        .am-suggest-panel { min-width: 12rem; }
    `],
})
export class SuggestInputC implements ControlValueAccessor {
    /** The names it proposes. */
    @Input() options: string[] = [];
    @Input() placeholder = '';
    @Input() inputId: string;
    @Input() ariaLabel: string;
    @Input() scrollHeight = '240px';
    /** Names, expressions : written in the monospaced font. */
    @Input() mono = false;
    @Input() invalid = false;
    /** A name of the list was chosen (clicked, or Enter on it). */
    @Output() picked = new EventEmitter<string>();

    @ViewChild('auto') auto: AutoComplete;

    value: string = null;
    shown: string[] = [];
    disabled = false;

    private onChange: (value: string) => void = () => {};
    private onTouched: () => void = () => {};

    complete(query: string) {
        const all = (this.options || []).filter(name => name != null && name !== '');
        const typed = (query || '').trim().toLowerCase();
        if (!typed || all.some(name => name.toLowerCase() === typed)) {
            this.shown = [...all];
            return;
        }
        const starts = all.filter(name => name.toLowerCase().startsWith(typed));
        const holds = all.filter(name => !name.toLowerCase().startsWith(typed) && name.toLowerCase().includes(typed));
        this.shown = [...starts, ...holds];
    }

    changed(value: string) {
        this.value = value;
        this.onChange(value);
    }

    touched() {
        this.onTouched();
    }

    /** For the code which focuses a field of an issue. */
    focus() {
        this.auto?.focusInput();
    }

    writeValue(value: string): void {
        this.value = value ?? null;
    }

    registerOnChange(fn: (value: string) => void): void {
        this.onChange = fn;
    }

    registerOnTouched(fn: () => void): void {
        this.onTouched = fn;
    }

    setDisabledState(disabled: boolean): void {
        this.disabled = disabled;
    }
}
