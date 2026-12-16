import { EventEmitter, Injectable } from '@angular/core';
import { MessageService } from 'primeng/api';
import * as _ from 'lodash';
import { IAPIResponse } from '../../assets/schema-types/types';
import { EConfirmationDialogStatus } from '../enums/EConfirmationDialogStatus';

/*
* Notifications via PrimeNG MessageService (<p-toast> lives in the app root).
* Public API (showSuccess/showError/showWarning/showInfo) is unchanged.
*/
@Injectable({ providedIn: 'root' })
export class NotificationCS {
    defaultTimeout = 7000;

    public dialog = {
        confirm: {
            message: '',
            confirmationDialogOpened: false,
            confirmationDialogStatus: new EventEmitter<EConfirmationDialogStatus>(),
            confirmationDialogOpenedUserInput: false,
            confirmationDialogStatusUserInput: new EventEmitter(),
        },
    };

    constructor(private messageService: MessageService) {
    }

    showSuccess(message: string, timeout?: number) {
        this.messageService.add({
            severity: 'success',
            summary: 'Success',
            detail: message,
            life: timeout || this.defaultTimeout,
        });
    }

    showError(message: string, timeout?: number) {
        this.messageService.add({
            severity: 'error',
            summary: 'Error',
            detail: message,
            life: timeout || this.defaultTimeout,
        });
    }

    showWarning(message: string, timeout?: number) {
        this.messageService.add({
            severity: 'warn',
            summary: 'Warning',
            detail: message,
            life: timeout || this.defaultTimeout,
        });
    }

    showInfo(message: string, timeout?: number) {
        this.messageService.add({
            severity: 'info',
            summary: 'Info',
            detail: message,
            life: timeout || this.defaultTimeout,
        });
    }

    showErrorFromResponse(res: IAPIResponse<any>, defaultResponse: string) {
        let message;

        // it can be string in case of download file.
        if (typeof res === 'string') {
            try {
                res = JSON.parse(res);
            } catch (e) {
            }
        }

        if (res && res?.errors?.length) {
            if (typeof res.errors[0] === 'string') message = res.errors[0];
            else message = (<any>res.errors[0]).reason || res.errors[0].message;
        } else {
            const err: Error = <any>res;
            console.error(err);
            message = err.message;
        }
        if (!message) message = _.get(res, 'error.message');
        this.showError(message || defaultResponse);
    }

    showErrorMessageFromErrorObject(error) {
        let message = _.get(error, 'error.errors[0].message');
        if (!message) message = error?.error?.message;
        if (!message) message = error?.message;
        if (message) this.showError(message);
    }
}
