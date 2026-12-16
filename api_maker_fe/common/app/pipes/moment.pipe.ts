import { Pipe, PipeTransform } from '@angular/core';
import { ConstantsCS } from '../services/constants-c.s';

declare let moment: any;

// noinspection AngularMissingOrInvalidDeclarationInModule
@Pipe({ name: 'moment' })
export class MomentPipe implements PipeTransform {
    constructor(
        public cs: ConstantsCS,
    ) {
    }

    transform(dateString: any, format?: string): any {
        if (!dateString) return '';
        const moment1 = moment(dateString);
        if (format) return moment1.format(format);
        else return moment1.format(this.cs.DATETIME_FORMAT_USER);
    }
}
