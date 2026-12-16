import { Component, Input, OnDestroy, OnInit } from '@angular/core';
import { EFormMode } from 'common/app/enums/EFormMode';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { InstanceS } from 'src/app/services/models/instance.s';
import { IInstance } from 'src/app/interfaces/shared/models/IInstance';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { EFormAction } from 'common/app/enums/EFormAction';
import { ISubscription } from 'rxjs-compat/Subscription';
import { GeneralCS } from 'common/app/services/general-c.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';

@Component({
    selector: 'app-w-collections-form',
    templateUrl: './collections-form.c.html',
})
export class CollectionsFormC implements OnInit, OnDestroy {
    @Input() data: IFormDataInstance<any>;

    loading = { form: false };
    EFormMode = EFormMode;
    form: FormGroup;
    subscriptions: ISubscription[] = [];

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private instanceS: InstanceS,
        private generalS: GeneralCS,
        public eventCenterS: EventCenterS,
    ) {
    }

    ngOnInit(): void {
        this.createForm();
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            this.form.enable();
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE) {
                this.form.reset();
                this.form.patchValue(this.data.formData);
            } else if (data.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                this.form.reset();
                this.form.patchValue(this.data.formData);
                this.form.disable();
            } else if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
                this.form.reset();
            }
        }));
    }

    createForm() {
        this.form = this.fb.group({
            name: <any>[null, [Validators.required]],
        });
    }

    showModal() {
        $('#idCollectionsForm').modal('show');
    }

    hideModal() {
        $('#idCollectionsForm').modal('hide');
    }

    async save() {
        const formData: IInstance = this.form.getRawValue();
        try {
            this.loading.form = true;
            const instance = this.eventCenterS.instance.selectedInstances.value[0];
            const database = this.eventCenterS.database.selectedDatabases.value[0].db;
            let res;
            if (this.data.mode === EFormMode.ADD) {
                res = await this.instanceS.createCollection<IInstance>(instance, database, formData).toPromise();
            } else if (this.data.mode === EFormMode.EDIT) {
                const oldCollectionName = this.data.formData.name;
                const payload = {
                    oldName: oldCollectionName,
                    newName: formData.name,
                };
                res = await this.instanceS.renameCollection<IInstance>(instance, database, payload).toPromise();
            }

            this.ns.showSuccess(`Collection ${this.data.mode === EFormMode.ADD ? 'added' : 'renamed'} successfully.`);
            this.data.eventChannel.emit({
                action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
            });
            this.loading.form = false;
        } catch (e) {
            console.log(e);
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save.');
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
