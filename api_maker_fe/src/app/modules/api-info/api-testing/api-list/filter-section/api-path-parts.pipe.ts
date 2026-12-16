import { Pipe, PipeTransform } from '@angular/core';

/** The path of an API cut in two : the folder part (« /custom-api/admin/ ») and the last part (« ConnectionStringTest »).
 *  The API dropdown draws the folder part faint, so the part which tells the APIs apart is read first.
 *  The two parts joined give back the path as it was. */
@Pipe({ name: 'apiPathParts' })
export class ApiPathPartsPipe implements PipeTransform {
    transform(url: string): { base: string, leaf: string } {
        if (!url) return { base: '', leaf: '' };
        const cut = url.lastIndexOf('/', url.length - 2);
        if (cut < 0) return { base: '', leaf: url };
        return { base: url.slice(0, cut + 1), leaf: url.slice(cut + 1) };
    }
}
