import { NgIf } from '@angular/common';
import { ChangeDetectionStrategy, Component, Input } from '@angular/core';
import { TooltipModule } from 'primeng/tooltip';
import { CodeLogoC } from '../code-logo/code-logo.c';
import { CodeLanguagesS, languageLabel, languageOf, runtimeLabel, runtimesOfLanguage } from '../../../services/utils/code-languages.s';

/**
 * The language a piece of code is written in, with its logo, and the runtime which runs it when its language has
 * several (TypeScript : Node.js, Bun, Deno). For the rows of a grid, the nodes of a tree, the header of a form.
 *
 * The runtime shown is the one which runs the code : the one the code names, else the one the settings of the
 * sandboxes name for its language (said in the tooltip, and shown lighter).
 *
 *     <app-code-language-badge [language]="row.codeLanguage" [runtime]="row.codeRuntime"></app-code-language-badge>
 *     <app-code-language-badge [language]="row.codeLanguage" [runtime]="row.codeRuntime" [compact]="true"></app-code-language-badge>
 *     <app-code-language-badge [language]="file.language" [showRuntime]="false"></app-code-language-badge>
 */
@Component({
    selector: 'app-code-language-badge',
    // Standalone : the components of `common` show it too (the utility classes, the test cases), without the shared module of the app.
    standalone: true,
    imports: [NgIf, TooltipModule, CodeLogoC],
    template: `
        <span class="clb" [class.clb--compact]="compact" [style.min-width.px]="compact && showRuntime ? size + 7 : null" [pTooltip]="tooltip" [tooltipPosition]="tooltipPosition" [attr.aria-label]="spoken" role="img">
            <app-code-logo [name]="shown" [size]="size"></app-code-logo>
            <span *ngIf="!compact" class="clb-name">{{ label }}</span>
            <ng-container *ngIf="hasRuntimes">
                <span *ngIf="!compact" class="clb-on">on</span>
                <app-code-logo [name]="runtimeShown" [size]="compact ? size - 4 : size - 3" [class.clb-under]="compact"></app-code-logo>
                <span *ngIf="!compact" class="clb-runtime" [class.clb-runtime--default]="!named">{{ runtimeName }}</span>
            </ng-container>
        </span>
    `,
    styleUrls: ['./code-language-badge.c.scss'],
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class CodeLanguageBadgeC {
    /** `codeLanguage` of the code : TypeScript when empty. */
    @Input() language: string;
    /** `codeRuntime` of the code : the runtime of the settings of the sandboxes when empty. */
    @Input() runtime: string;
    /** The logos only : the names are in the tooltip. */
    @Input() compact = false;
    /** The side of the logo of the language, in pixels. */
    @Input() size = 16;
    @Input() tooltipPosition = 'top';
    /** `false` where the runtime which ran the code is not known (a file of the coverage) : the language alone is shown. */
    @Input() showRuntime = true;

    constructor(private codeLanguagesS: CodeLanguagesS) {
    }

    get shown(): string {
        return languageOf(this.language);
    }

    get label(): string {
        return languageLabel(this.language);
    }

    /** A language which runs on several runtimes says which one runs the code. */
    get hasRuntimes(): boolean {
        return this.showRuntime && runtimesOfLanguage(this.language).length > 1;
    }

    /** The code names its runtime : else it runs on the one of the settings of the sandboxes. */
    get named(): boolean {
        return runtimesOfLanguage(this.language).includes((this.runtime || '').toLowerCase());
    }

    get runtimeShown(): string {
        return this.codeLanguagesS.runtimeOf(this.language, this.runtime);
    }

    get runtimeName(): string {
        return runtimeLabel(this.runtimeShown);
    }

    get spoken(): string {
        if (!this.showRuntime) return this.label;
        return this.codeLanguagesS.spoken(this.language, this.runtime);
    }

    get tooltip(): string {
        if (!this.hasRuntimes) return this.compact ? this.label : '';
        return this.named ? this.spoken : `${this.spoken} : the runtime of Sandbox Settings`;
    }
}
