import { Component, EventEmitter, Input, OnDestroy, OnInit, Output } from '@angular/core';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EFormAction } from '../../enums/EFormAction';
import { EFormMode } from '../../enums/EFormMode';
import { IEventData, IFormDataInstance } from '../../enums/IFormDataInstance';
import { ConstantsCS } from '../../services/constants-c.s';
import { GeneralCS } from '../../services/general-c.s';
import { NotificationCS } from '../../services/notification-c.s';
import { IApiVersion, IApiVersion_P } from '../../interfaces/shared/models/IApiVersion';

@Component({
    selector: 'app-versions-modal',
    templateUrl: './versions-modal.c.html',
})
export class VersionsModalC implements OnInit, OnDestroy {
    @Input() data: IFormDataInstance<any>;
    @Input() codeVersions: IApiVersion[];
    @Input('modalId') modalId: string;

    loading = { form: false };
    EFormMode = EFormMode;
    form: FormGroup;
    subscriptions: ISubscription[] = [];
    @Output('saveVerCode') saveVerCode = new EventEmitter<any>();

    constructor(private fb: FormBuilder,
                private ns: NotificationCS,
                public generalS: GeneralCS,
                public constantsS: ConstantsCS,
    ) {
    }

    async ngOnInit() {
        this.createForm();
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            this.form.enable();
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE) {
                if (this.data.formData.version === '-1') this.data.formData.version = 'Original';
                this.form.patchValue(this.data.formData);
            } else if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
                this.form.reset();
                this.generalS.generateVersion('patch', this.codeVersions[this.codeVersions.length - 1], this.form, 'version');
                this.form.patchValue({
                    name: this.form.value.version,
                });
            }
        }));
    }

    createForm() {
        this.form = this.fb.group(<IApiVersion_P>{
            name: <any>[null, [Validators.required]],
            version: <any>[null, [
                Validators.required,
                Validators.pattern(this.generalS.apiVersionRegex2),
            ]],
            isActive: <any>[false, []],
        });
    }

    itemName_bak: string;
    showModal(itemName: string) {
        setTimeout(() => {
            if (itemName) {
                this.itemName_bak = itemName;
                this.form.get('name').setValue(`${itemName} ${(<string>this.form.value.version).replaceAll('.', '_')}`);
            }
        }, 100);
        $(`#${this.modalId}`).modal('show');
    }

    hideModal() {
        $(`#${this.modalId}`).modal('hide');
    }

    genVersion(type) {
        this.generalS.generateVersion(type, this.codeVersions[this.codeVersions.length - 1], this.form, 'version');

        if (this.itemName_bak) {
            this.form.get('name').setValue(`${this.itemName_bak} ${(<string>this.form.value.version).replaceAll('.', '_')}`);
        }
    }

    async save() {
        const formData: any = this.form.getRawValue();
        if (formData.name === 'Original') return this.ns.showWarning('You can not Add Original version name.');
        try {
            this.loading.form = true;
            let res;
            if (this.data.mode === EFormMode.ADD) res = formData;
            else if (this.data.mode === EFormMode.EDIT) res = Object.assign(this.data.formData, formData);
            // if (this.data.mode === EFormMode.ADD) this.ns.showSuccess(this.constantsS.version.addSuccess);
            // else this.ns.showSuccess(this.constantsS.version.editSuccess);
            this.data.eventChannel.emit({
                action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
                data: res,
            });
            this.saveVerCode.emit(res);
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save versions.');
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
