import { Pipe, PipeTransform } from '@angular/core';

// noinspection AngularMissingOrInvalidDeclarationInModule
@Pipe({
    name: 'twoPrecision',
})
export class TwoPrecisionPipe implements PipeTransform {
    constructor() {
    }

    transform(x: any, args?: any): any {
        if (x) {
            try {
                return Number(Number(x).toFixed(2));
            } catch (e) {
                return 0;
            }
        } else {
            return 0;
        }
    }
}
