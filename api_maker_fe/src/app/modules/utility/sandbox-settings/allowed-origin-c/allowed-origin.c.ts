import { Component, EventEmitter, Input, OnDestroy, OnInit, Output } from '@angular/core';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EFormMode } from '../../../../../../common/app/enums/EFormMode';
import { IFormDataInstance } from '../../../../../../common/app/enums/IFormDataInstance';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { EventCenterCS } from '../../../../../../common/app/services/event-center-c.s';
import { NotificationCS } from '../../../../../../common/app/services/notification-c.s';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { UserS } from '../../../../services/models/user.s';
import { ConstantsS } from '../../../../services/utils/constants.s';

@Component({
    selector: 'allowed-origin-c',
    templateUrl: './allowed-origin.c.html',
})
export class AllowedOriginC implements OnInit, OnDestroy {
    modalId: string = 'idAllowedOriginModal';
    subscriptions: ISubscription[] = [];

    @Input('allowedOrigins') allowedOriginsGridData: { name: string }[] = [];
    @Output('saveSettings') saveSettings = new EventEmitter();

    gridKeyAllowedOrigins = 'name';
    allowedOriginModel = {
        domainName: '',
        domainNameBak: '',
    };

    exampleOrigin = location.origin;

    allowedOriginData: IFormDataInstance<unknown> = {
        mode: EFormMode.ADD,
    };

    EFormMode = EFormMode;
    selectedRowsUI: { name: string }[] = [];

    constructor(
        private authCS: AuthCS<IUser>,
        private userS: UserS,
        private eventCenterCS: EventCenterCS,
        private notificationS: NotificationCS,
        public cs: ConstantsS,
        private confirmationService: ConfirmationService,
    ) {
    }

    ngOnInit() {
    }

    async save() {
        if (this.allowedOriginData.mode === EFormMode.ADD) {
            const addObj = { name: this.allowedOriginModel.domainName };
            this.allowedOriginsGridData.push(addObj);
        } else {
            const objIndex = this.allowedOriginsGridData.findIndex(obj => obj.name === this.allowedOriginModel.domainNameBak);
            this.allowedOriginsGridData[objIndex].name = this.allowedOriginModel.domainName;
        }
        this.allowedOriginsGridData = _.uniqBy(this.allowedOriginsGridData, 'name');
        this.saveSettings.emit();
        this.hideAllowedOriginModal();
    }

    showAllowedOriginModal() {
        $(`#idAllowedOriginModal`).modal('show');
    }

    hideAllowedOriginModal() {
        $(`#idAllowedOriginModal`).modal('hide');
    }

    async addAllowedOrigin() {
        this.allowedOriginModel.domainNameBak = this.allowedOriginModel.domainName = '';
        this.allowedOriginData.mode = EFormMode.ADD;
        this.showAllowedOriginModal();
    }

    async editAllowedOrigin(event, dataItem) {
        this.allowedOriginModel.domainNameBak = this.allowedOriginModel.domainName = dataItem.name;
        this.allowedOriginData.mode = EFormMode.EDIT;
        this.showAllowedOriginModal();
    }

    doubleClick() {
        this.editAllowedOrigin(null, this.selectedRowsUI[0]).then();
    }

    async removeAllowedOrigin(event, dataItem) {
        this.confirmationService.confirm({
            message: this.cs.amUserSandboxDepSetting.removePermanentAllowedOriginConfirm(dataItem?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removeAO(event, dataItem);
            },
        });
    }

    async removeAO(event, dataItem) {
        const objIndex = this.allowedOriginsGridData.findIndex(obj => obj.name === dataItem.name);
        this.allowedOriginsGridData.splice(objIndex, 1);
        this.saveSettings.emit();
    }

    ngOnDestroy(): void {
        for (const sub of this.subscriptions) sub.unsubscribe();
    }
}
