import { Component, Input, OnDestroy, OnInit } from '@angular/core';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EFormMode } from '../../enums/EFormMode';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { ICustomApi, ICustomApi_P } from '../../interfaces/shared/models/ICustomApi';
import { ConstantsCS } from '../../services/constants-c.s';
import { FEStoreCS } from '../../services/fe-store-c.s';
import { GeneralCS } from '../../services/general-c.s';
import { NotificationCS } from '../../services/notification-c.s';

@Component({
    selector: 'app-clone-api-modal',
    templateUrl: './clone-api-modal.c.html',
})
export class CloneApiModalC implements OnInit, OnDestroy {
    @Input('modalId') modalId: string;
    @Input('hostAndPort') hostAndPort: string;
    @Input('modelApiPaths') modelApiPaths: EModelApiPaths;
    EModelApiPaths = EModelApiPaths;

    loading = { form: false };
    EFormMode = EFormMode;
    form: FormGroup;
    subscriptions: ISubscription[] = [];
    inputFormId;
    callback: Function;
    validationsAdded = false;

    constructor(private fb: FormBuilder,
                private ns: NotificationCS,
                public generalS: GeneralCS,
                private feStoreCS: FEStoreCS,
                public constantsS: ConstantsCS) {
    }

    async ngOnInit() {
        this.createForm();
    }

    createForm() {
        this.form = this.fb.group(<any><ICustomApi_P>{
            name: <any>[null, [Validators.required]],
            // label: <any>[null, [Validators.required]],
            path: <any>[null, [Validators.required, Validators.minLength(3), Validators.maxLength(200), Validators.pattern('[/a-zA-Z0-9_-]*$')]],
        });
    }

    async showModal(formId: string, newValidations: any[], callback: Function) {
        $(`#${this.modalId}`).modal('show');
        this.form.enable();
        this.form.reset();
        this.inputFormId = formId;
        this.callback = callback;

        if (newValidations?.length && !this.validationsAdded) {
            const nameControl = this.form.get('name');
            const existingValidators = nameControl.validator ? [nameControl.validator] : [];
            const newValidators = [...existingValidators, ...newValidations];
            nameControl.setValidators(newValidators);
            nameControl.updateValueAndValidity();

            this.validationsAdded = true;
        }
    }

    hideModal() {
        $(`#${this.modalId}`).modal('hide');
    }

    setValueInForm() {
        // this.form.get('label').setValue(this.form.get('name').value);
        this.form.get('path').setValue('/' + this.form.get('name').value.split(' ').join('-').toLowerCase());
    }

    setPathValue(event) {
        this.form.get('path').setValue(event.target.value.split(' ').join('-').toLowerCase());
    }

    async save() {
        const formData: ICustomApi = this.form.getRawValue();
        try {
            this.loading.form = true;
            let res;
            if (this.modelApiPaths === EModelApiPaths.CUSTOM_APIS) {
                const fullApiObj: ICustomApi = (<any>await this.feStoreCS.getByIdFunction<ICustomApi>(this.hostAndPort, this.inputFormId).toPromise()).data;
                const oldApiClone: ICustomApi = JSON.parse(JSON.stringify(fullApiObj));
                delete oldApiClone._id;
                delete oldApiClone.createdAt;
                delete oldApiClone.updatedAt;
                delete oldApiClone.guid;
                for (const version of oldApiClone?.versions || []) delete version._id;

                oldApiClone.functionBasicInfo = oldApiClone.functionBasicInfo.replace(`name: '${oldApiClone.name}',`, `name: '${formData.name.trim()}',`);
                oldApiClone.functionBasicInfo = oldApiClone.functionBasicInfo.replace(`name: "${oldApiClone.name}",`, `name: '${formData.name.trim()}',`);
                oldApiClone.functionBasicInfo = oldApiClone.functionBasicInfo.replace(`path: '${oldApiClone.path}',`, `path: '${formData.path.trim()}',`);
                oldApiClone.functionBasicInfo = oldApiClone.functionBasicInfo.replace(`path: "${oldApiClone.path}",`, `path: '${formData.path.trim()}',`);

                res = await this.feStoreCS.postFunction<ICustomApi>(this.hostAndPort, oldApiClone).toPromise();
            }
            this.ns.showSuccess('Success');
            if (res.success) this.hideModal();
            this.callback(true);
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save.');
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
