import { Injectable } from '@angular/core';
import { EventCenterS } from '../../../../services/utils/event-center.s';

@Injectable({ providedIn: 'root' })
export class DbCellCommonS {
    constructor(
        private es: EventCenterS,
    ) {
    }

    public extractNameAndSetForLogTable(checkedKeys: string[], map: any, esName: string, mapProperty: string) {
        const nameArr = [];
        for (const checkedKey of checkedKeys) {
            const mapValue = map[checkedKey];
            nameArr.push(mapValue[mapProperty]);
        }
        this.es.filterInLog[esName].next(nameArr);
    }
}
