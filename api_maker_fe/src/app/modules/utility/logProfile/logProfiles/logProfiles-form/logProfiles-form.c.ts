import { Component, Input, OnDestroy, OnInit } from '@angular/core';
import { EFormMode } from 'common/app/enums/EFormMode';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { EFormAction } from 'common/app/enums/EFormAction';
import { ISubscription } from 'rxjs-compat/Subscription';
import { GeneralCS } from 'common/app/services/general-c.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { IModelBaseProps } from '../../../../../../assets/schema-types/InterfaceProps';
import { LogProfileS } from '../../../../../services/models/logProfile.s';
import { ILogProfile, ILogProfile_P } from '../../../../../interfaces/shared/models/ILogProfile';
import { AuthCS } from '../../../../../../../common/app/services/auth-c.s';
import { IUser } from '../../../../../interfaces/shared/models/IUser';
import { EGitSyncType } from 'src/app/enums/shared/git/EGitSyncType';

@Component({
    selector: 'app-w-logProfiles-form',
    templateUrl: './logProfiles-form.c.html',
})
export class LogProfilesFormC implements OnInit, OnDestroy {
    EGitSyncType = EGitSyncType;
    @Input() data: IFormDataInstance<ILogProfile>;

    loading = { form: false };
    EFormMode = EFormMode;
    form: FormGroup;
    subscriptions: ISubscription[] = [];

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private logProfileS: LogProfileS,
        private generalS: GeneralCS,
        private authCS: AuthCS<IUser>,
        public constantsS: ConstantsS,
    ) {
    }

    ngOnInit(): void {
        this.createForm();
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            this.form.enable();
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE) {
                const res = await this.logProfileS.getById<ILogProfile>(this.data.formData._id).toPromise();
                this.form.reset();
                this.form.patchValue(res.data);
            } else if (data.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                const res = await this.logProfileS.getById<ILogProfile>(this.data.formData._id).toPromise();
                this.form.reset();
                this.form.patchValue(res.data);
                this.form.disable();
            } else if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
                this.form.reset();
                this.setDefaultValuesInForm();
            }
        }));
    }

    createForm() {
        this.form = this.fb.group(<ILogProfile_P>{
            name: <any>[null, [Validators.required]],
            isDefault: <any>[true, []],
        });
    }

    setDefaultValuesInForm() {
        this.form.patchValue(<ILogProfile_P>{ isDefault: true });
    }

    showModal() {
        $('#idLogProfileForm').modal('show');
    }

    hideModal() {
        $('#idLogProfileForm').modal('hide');
    }

    async save() {
        const formData: ILogProfile = this.form.getRawValue();
        formData.user = this.authCS.getUserId();
        try {
            this.loading.form = true;

            let res;
            if (this.data.mode === EFormMode.ADD) res = await this.logProfileS.post<ILogProfile>(formData).toPromise();
            else if (this.data.mode === EFormMode.EDIT) res = await this.logProfileS.put<ILogProfile>(this.data.formData._id, formData, { select: IModelBaseProps._id }).toPromise();

            if (this.data.mode === EFormMode.ADD) this.ns.showSuccess(this.constantsS.logProfile.addSuccess);
            else this.ns.showSuccess(this.constantsS.logProfile.editSuccess);
            this.data.eventChannel.emit({
                action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
            });
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save log profile.');
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
