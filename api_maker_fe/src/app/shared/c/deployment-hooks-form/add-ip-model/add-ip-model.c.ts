import { Component, OnDestroy, OnInit } from '@angular/core';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EFormMode } from '../../../../../../common/app/enums/EFormMode';
import { GeneralCS } from '../../../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../../../common/app/services/notification-c.s';
import { IHookAllowedIP } from '../../../../interfaces/shared/models/IDeploymentHooks';

@Component({
    selector: 'app-add-ip-model',
    templateUrl: './add-ip-model.c.html',
})
export class AddIpModelC implements OnInit, OnDestroy {
    loading = { form: false };
    mode: string = EFormMode.ADD;
    EFormMode = EFormMode;
    callback: Function;
    subscriptions: ISubscription[] = [];
    form: FormGroup;

    constructor(public generalS: GeneralCS,
                private fb: FormBuilder,
                private ns: NotificationCS) {
    }

    ngOnInit(): void {
        this.createForm();
    }

    createForm() {
        this.form = this.fb.group(<IHookAllowedIP>{
            hookAllowedIP: <any>[null, [Validators.required]],
        });
    }

    showModal(callback: any) {
        this.loading.form = true;
        this.form.reset();
        $('#idAddPsModal').modal('show');
        this.callback = callback;
        this.loading.form = false;
    }

    hideModal() {
        $('#idAddPsModal').modal('hide');
    }

    async save() {
        const formData: IHookAllowedIP = this.form.getRawValue();
        formData._id = this.generalS.generateMongoObjectId();
        if (!(formData.hookAllowedIP || '').trim()) {
            this.ns.showWarning(`Please provide all fields.`);
            this.loading.form = false;
            return;
        }
        try {
            this.loading.form = true;
            this.hideModal();
            this.callback(true, formData);
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save data.');
            this.callback(false);
        }
        this.hideModal();
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
