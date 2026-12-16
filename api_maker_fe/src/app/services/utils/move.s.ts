import { Injectable } from '@angular/core';
import { IAmEventListener } from '../../interfaces/shared/models/IAmEvent';
import { IApiHook } from '../../interfaces/shared/models/IApiVersion';

@Injectable({ providedIn: 'root' })
export class MoveS {
    constructor() {
    }

    moveUP(event, rowIndex: number, rows: IAmEventListener | IApiHook[], selectedRows: any[]) {
        event.stopImmediatePropagation();
        const upMe = rows[rowIndex];
        const backup = rows[rowIndex - 1];
        rows[rowIndex - 1] = upMe;
        rows[rowIndex] = backup;
        selectedRows.length = 0;
    }

    moveDown(event, rowIndex: number, rows: IAmEventListener | IApiHook[], selectedRows: any[]) {
        event.stopImmediatePropagation();
        const downMe = rows[rowIndex];
        const backup = rows[rowIndex + 1];
        rows[rowIndex + 1] = downMe;
        rows[rowIndex] = backup;
        selectedRows.length = 0;
    }
}
