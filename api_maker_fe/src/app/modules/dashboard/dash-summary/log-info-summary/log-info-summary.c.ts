import { Component, EventEmitter, Input, OnInit, ViewChild } from '@angular/core';
import { ConfirmationService } from 'primeng/api';
import { ISumDashLogInformation } from '../../../../interfaces/shared/dashboard/ISummaryDashboard';
import { NotificationCS } from '../../../../../../common/app/services/notification-c.s';
import { InstanceS } from '../../../../services/models/instance.s';
import { ConstantsS } from '../../../../services/utils/constants.s';
import { IFormDataInstance } from '../../../../../../common/app/enums/IFormDataInstance';
import { ILogProfile } from '../../../../interfaces/shared/models/ILogProfile';
import { EFormMode } from '../../../../../../common/app/enums/EFormMode';
import { EFormAction } from '../../../../../../common/app/enums/EFormAction';
import { LogProfileModelC } from '../log-profile-model/log-profile-model.c';

@Component({
    selector: 'app-log-info-summary',
    templateUrl: './log-info-summary.c.html',
    styles: [],
})
export class LogInfoSummaryC implements OnInit {
    @Input() logInfo: ISumDashLogInformation;
    @Input() name: string;

    data: IFormDataInstance<ILogProfile> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    @ViewChild('logProfileModelC') logProfileModelC: LogProfileModelC;

    constructor(private ns: NotificationCS,
                private confirmationService: ConfirmationService,
                private instanceS: InstanceS,
                public constantsS: ConstantsS) {
    }

    ngOnInit() {
    }

    async clearLogsDialog() {
        this.confirmationService.confirm({
            message: this.constantsS.cache.removePermanentConfirm,
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.clearLogs();
            },
        });
    }

    async clearLogs() {
        const res = await this.instanceS.resetCache().toPromise();
        if (res.success) {
            this.ns.showSuccess('Success');
        } else {
            this.ns.showErrorFromResponse(res, this.constantsS.redis.removePermanentError);
        }
    }

    showLogProfileModel() {
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.logProfileModelC.showModal();
    }
}
