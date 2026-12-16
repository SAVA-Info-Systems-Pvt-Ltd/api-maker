import { Pipe, PipeTransform } from '@angular/core';

const IS_MAC = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform);

/** A shortcut as this keyboard writes it : `'S' | shortcut` → "⌘S" on a Mac, "Ctrl+S" elsewhere. */
@Pipe({
    name: 'shortcut',
})
export class ShortcutPipe implements PipeTransform {
    transform(key: string): string {
        return IS_MAC ? `⌘${key}` : `Ctrl+${key}`;
    }
}
