import { Component, OnInit } from '@angular/core';
import { EConfirmationDialogStatus } from 'common/app/enums/EConfirmationDialogStatus';
import { NotificationCS } from 'common/app/services/notification-c.s';

// noinspection AngularMissingOrInvalidDeclarationInModule
@Component({
    selector: 'app-confirmation-dialog-user-input',
    templateUrl: './confirmation-dialog-user-input.c.html',
})
export class ConfirmationDialogOUserInputC implements OnInit {
    EConfirmationDialogStatus = EConfirmationDialogStatus;
    amount: number;
    display: boolean = true;

    constructor(
        public notificationS: NotificationCS,
    ) {
    }

    ngOnInit() {
    }

    public close(status?: EConfirmationDialogStatus) {
        const responseObj = <any>{
            status,
            amount: this.amount,
        };
        this.notificationS.dialog.confirm.confirmationDialogOpenedUserInput = false;
        this.notificationS.dialog.confirm.confirmationDialogStatusUserInput.emit(responseObj);
    }
}
