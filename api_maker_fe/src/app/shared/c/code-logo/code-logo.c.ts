import { NgSwitch, NgSwitchCase, NgSwitchDefault } from '@angular/common';
import { ChangeDetectionStrategy, Component, Input } from '@angular/core';

/** The logo which stands for each language (`codeLanguage`) and each runtime (`codeRuntime`). */
const LOGO_OF: { [name: string]: string } = {
    typescript: 'typescript',
    ts: 'typescript',
    javascript: 'javascript',
    js: 'javascript',
    node: 'node',
    bun: 'bun',
    deno: 'deno',
};

/**
 * The logo of a language (`typescript`, `javascript`) or of a runtime (`node`, `bun`, `deno`).
 *
 * The logos are drawn here : no file is loaded for them, so a grid of a hundred rows shows its logos with its rows,
 * and each keeps its own colours in every theme. A name nobody drew a logo for shows the sign of code.
 *
 *     <app-code-logo name="typescript"></app-code-logo>
 *     <app-code-logo name="bun" [size]="12"></app-code-logo>
 */
@Component({
    selector: 'app-code-logo',
    // Standalone : the components of `common` show it too (the utility classes), without the shared module of the app.
    standalone: true,
    imports: [NgSwitch, NgSwitchCase, NgSwitchDefault],
    templateUrl: './code-logo.c.html',
    styles: [
        ':host { display: inline-flex; flex: none; line-height: 0; vertical-align: middle; }',
        '.clg { display: block; overflow: visible; }',
    ],
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class CodeLogoC {
    /** A `codeLanguage` or a `codeRuntime`. */
    @Input() name: string;
    /** The side of the logo, in pixels. */
    @Input() size = 16;

    get logo(): string {
        return LOGO_OF[(this.name || '').toLowerCase()] || 'code';
    }
}
