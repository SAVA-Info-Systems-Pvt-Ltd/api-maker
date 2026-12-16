import { Pipe, PipeTransform } from '@angular/core';
import { ThemeCS } from '../services/theme-c.s';
import { EThemeType } from '../enums/EThemeType';

/**
 * Swaps an SVG icon path to its `-light.svg` variant when the app is in LIGHT theme,
 * e.g. `/assets/images/icons/database.svg` -> `/assets/images/icons/database-light.svg`.
 *
 * Only icons that actually HAVE a light variant are swapped (see LIGHT_ICONS) — anything
 * else (vendor/brand logos like npm/git, the database marks, the already-theme-handled
 * logo-* files of assets/brand, etc.) is returned unchanged so nothing 404s.
 *
 * Impure so it re-evaluates on theme toggle (a cheap string op, safe to run per CD cycle).
 *
 * Usage: <img [src]="'/assets/images/icons/database.svg' | themeIcon">
 */
@Pipe({
    name: 'themeIcon',
    pure: false,
})
export class ThemeIconPipe implements PipeTransform {
    /** Basenames (without `.svg`) that have a generated `-light.svg` variant. */
    private static readonly LIGHT_ICONS = new Set<string>([
        'api-group', 'api-maker-deployment', 'api-user', 'custom', 'database', 'database-installer', 'db-m',
        'db-token-generator', 'dev', 'diagram', 'event', 'git-integration', 'increment', 'log', 'log-profile',
        'native-process-logs', 'nodes', 'process_initializers', 'sandbox', 'schedulers', 'secret', 'security-report',
        'ssr-websites', 'systems', 'test-cases', 'testing', 'typescript', 'utility', 'web',
        // logos
        'logo_docs',
        // editor tools
        'placeholder_thumbnail_json',
    ]);

    constructor(private themeS: ThemeCS) {}

    transform(path: string | null | undefined): string | null | undefined {
        if (!path || typeof path !== 'string') return path;
        if (this.themeS.theme.value !== EThemeType.LIGHT) return path;
        if (!path.endsWith('.svg') || path.endsWith('-light.svg')) return path;

        // Extract the basename (no directory, no extension) and only swap known light icons.
        const slash = path.lastIndexOf('/');
        const base = path.slice(slash + 1, path.length - 4); // strip ".svg"
        if (!ThemeIconPipe.LIGHT_ICONS.has(base)) return path;

        return path.slice(0, path.length - 4) + '-light.svg';
    }
}
