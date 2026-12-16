import { ChangeDetectionStrategy, ChangeDetectorRef, Component, OnInit } from '@angular/core';
import { ConfirmationService } from 'primeng/api';
import { IGeneralProps } from '../../../../../assets/schema-types/InterfaceProps';
import { NotificationCS } from '../../../../../../common/app/services/notification-c.s';
import { ConstantsS } from '../../../../services/utils/constants.s';
import { InstanceS } from '../../../../services/models/instance.s';
import * as _ from 'lodash';
import { GeneralCS } from '../../../../../../common/app/services/general-c.s';
import { IAutoIncrements } from '../../../../interfaces/shared/models/IAutoIncrements';

@Component({
    selector: 'app-auto-increment-list',
    templateUrl: './auto-increment-list.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class AutoIncrementListC implements OnInit {
    loading = {
        grid: false,
        form: false,
    };

    rows: IAutoIncrements[] = [];
    rowsMap: { [id: string]: IAutoIncrements } = {};
    gridKey = IGeneralProps.id;
    idCounter = 0;
    val;

    selectedRows: IAutoIncrements[] = [];

    constructor(public ns: NotificationCS,
                private confirmationService: ConfirmationService,
                public constantsS: ConstantsS,
                public instanceS: InstanceS,
                private cd: ChangeDetectorRef,
                public generalS: GeneralCS) {
    }

    ngOnInit() {
        this.loadGridData();
        this.generalS.setNewTitle('Auto Increments');
    }

    async loadGridData() {
        this.loading.grid = true;
        this.selectedRows = [];
        const res = <any>await this.instanceS.getAllAutoIncrement().toPromise();
        this.rows = res.data;
        this.idCounter = 0;
        for (const item of this.rows) item.id = this.idCounter++;
        this.rowsMap = _.keyBy(this.rows, this.gridKey);
        this.loading.grid = false;
        this.cd.detectChanges();
    }

    async edit() {
        if (this.selectedRows.length) {
            $('#idEditIncrement').modal('show');
            // this.val = this.rowsMap[this.selectedRows[0]].value;
            this.val = this.selectedRows[0].value;
        }
    }

    async removePermanentDialog() {
        this.confirmationService.confirm({
            message: this.constantsS.autoIncrement.removePermanentConfirm(this.selectedRows[0]?.key),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        this.loading.grid = true;
        const dataItem = this.selectedRows[0];
        const res = await this.instanceS.deleteAutoIncrement<any>(dataItem).toPromise();
        this.loading.grid = false;
        if (res.success) {
            this.ns.showSuccess(this.constantsS.autoIncrement.removePermanent);
            await this.loadGridData();
        } else {
            this.ns.showErrorFromResponse(res, this.constantsS.autoIncrement.removePermanentError);
        }
    }

    async update() {
        if (!this.val) return this.ns.showWarning('Please Provide Value');
        if (this.val < 1) return this.ns.showWarning('Please Provide Positive Value');
        // const dataItem = this.rowsMap[this.selectedRows[0].id];
        const dataItem = this.selectedRows[0];
        dataItem.value = this.val;
        try {
            this.loading.grid = true;
            const res = await this.instanceS.updateAutoIncrementKey<any>(dataItem).toPromise();
            if (res) {
                this.ns.showSuccess(this.constantsS.autoIncrement.editSuccess);
                await this.loadGridData();
                $('#idEditIncrement').modal('hide');
                this.val = null;
            }
            this.loading.grid = false;
        } catch (e) {
            this.loading.grid = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to update.');
        }
        this.cd.detectChanges();
    }
}
