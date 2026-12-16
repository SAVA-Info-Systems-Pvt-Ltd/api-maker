import { Component, OnInit, ViewChild } from '@angular/core';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { EInstanceApiWidgetMode } from 'src/app/enums/pages/api-settings/EInstanceApiWidgetMode';
import { InsertCodeModalC } from '../../../../../../common/app/components/insert-code-modal/insert-code-modal.c';
import { environment } from '../../../../../environments/environment';
import { GeneralCS } from 'common/app/services/general-c.s';

@Component({
    selector: 'app-db-cell-layout',
    templateUrl: './db-cell-layout.c.html',
})
export class DbCellLayoutC implements OnInit {
    EInstanceApiWidgetMode = EInstanceApiWidgetMode;
    DOCS_HOST_PORT = environment.DOCS_HOST_PORT;

    @ViewChild('insertCodeModalC') insertCodeModalC: InsertCodeModalC;

    constructor(
        public eventCenterS: EventCenterS,
        public generalS: GeneralCS,
    ) {
    }

    ngOnInit(): void {
        this.generalS.setNewTitle('Database Cell');
        this.eventCenterS.group.apisRegex = <any>{};
        this.eventCenterS.instance.selectedInstances.next([]);
        this.eventCenterS.database.selectedDatabases.next([]);
        this.eventCenterS.collection.selectedCollections.next([]);
    }
}
