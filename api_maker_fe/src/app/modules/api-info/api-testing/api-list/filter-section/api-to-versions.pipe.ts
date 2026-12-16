import { Pipe, PipeTransform } from '@angular/core';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { IApiHook, IApiVersion } from 'src/app/interfaces/shared/models/IApiVersion';

@Pipe({ name: 'apiToVersions' })
export class ApiToVersionsPipe implements PipeTransform {
    constructor(
        public cs: ConstantsS,
    ) {
    }

    transform(version: IApiVersion): IApiHook[] {
        let hooks: IApiHook[];
        if (!version) hooks = [];
        else hooks = [...(version.preHooks || []), ...(version.postHooks || [])];
        return hooks;
    }
}
