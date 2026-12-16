import { Pipe, PipeTransform } from '@angular/core';

/** The initials of a name, for an avatar : "Mayur Patel" → "MP", nothing typed yet → "?". */
@Pipe({
    name: 'initials',
})
export class InitialsPipe implements PipeTransform {
    transform(name: string): string {
        const words = String(name || '').trim().split(/\s+/).filter(word => word);
        return words.slice(0, 2).map(word => word[0]).join('').toUpperCase() || '?';
    }
}
