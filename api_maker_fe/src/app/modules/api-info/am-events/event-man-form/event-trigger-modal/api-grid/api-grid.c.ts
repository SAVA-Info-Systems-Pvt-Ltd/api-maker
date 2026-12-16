import { ChangeDetectorRef, Component, EventEmitter, Input, OnInit, Output } from '@angular/core';
import { IModelBaseProps } from '../../../../../../../assets/schema-types/InterfaceProps';
import { EAPIIdToName } from '../../../../../../enums/shared/EAPIId';
import { ISupportedAPI } from '../../../../../../interfaces/shared/pages/api-list/ISupportedAPI';
import { EventCenterS } from '../../../../../../services/utils/event-center.s';
import { EAPICategory, EAPICategoryNames } from '../../../../../../enums/shared/EAPICategory';

@Component({
    selector: 'app-api-grid',
    templateUrl: './api-grid.c.html',
})
export class ApiGridC implements OnInit {
    @Input() rows: ISupportedAPI[];
    @Input() mode: string;
    /** Off inside a dialog body which scrolls itself : one scrollbar, not two. */
    @Input() scrollable = true;

    selectedRows: string[] = [];
    gridKey = IModelBaseProps._id;
    EAPICategory = EAPICategory;
    @Output() deleteAPIAddInBack = new EventEmitter<any>();
    EAPICategoryNames = EAPICategoryNames;
    EAPIIdToName = EAPIIdToName;

    constructor(public ec: EventCenterS,
                public cd: ChangeDetectorRef) {
    }

    ngOnInit() {
    }

    async unSelectApi(event, dataItem) {
        event.stopPropagation();
        event.preventDefault();
        this.rows.splice(this.rows.indexOf(dataItem), 1); // keep this on top of below code, it is causing issue in removing item.
        if (this.mode === 'EVENT_TRIGGER_MODEL') {
            const index = this.ec.eventTrigger.allApiIds.indexOf(dataItem._id);
            if (index !== -1) this.ec.eventTrigger.allApiIds.splice(index, 1);
            this.deleteAPIAddInBack.emit(dataItem);
        } else if (this.mode === 'EVENT_FORM_MODEL') {
            const index = this.ec.eventTrigger.triggerOnApisArr.findIndex(v => v._id === dataItem._id);
            if (index !== -1) this.ec.eventTrigger.triggerOnApisArr.splice(index, 1);
        }
    }
}
