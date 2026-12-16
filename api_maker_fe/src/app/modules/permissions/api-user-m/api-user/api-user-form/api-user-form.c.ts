import { Component, Input, OnDestroy, OnInit } from '@angular/core';
import { EFormMode } from 'common/app/enums/EFormMode';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { EFormAction } from 'common/app/enums/EFormAction';
import { ISubscription } from 'rxjs-compat/Subscription';
import { GeneralCS } from 'common/app/services/general-c.s';
import { ApiUserS } from 'src/app/services/models/api-user.s';
import { IApiUser, IApiUser_P } from 'src/app/interfaces/shared/models/IApiUser';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { IModelBaseProps } from '../../../../../../assets/schema-types/InterfaceProps';
import { AuthCS } from '../../../../../../../common/app/services/auth-c.s';
import { IQueryFormat } from '../../../../../../assets/schema-types/types';
import { IUser } from '../../../../../interfaces/shared/models/IUser';
import { IBaseDropdown } from '../../../../../interfaces/shared/IBaseDropdown';
import { InstanceS } from '../../../../../services/models/instance.s';
import { EventCenterS } from '../../../../../services/utils/event-center.s';
import { ISecret, ISecret_P } from '../../../../../interfaces/shared/models/ISecret';
import { SecretS } from '../../../../../services/models/secret.s';
import { EGitSyncType } from 'src/app/enums/shared/git/EGitSyncType';

@Component({
    selector: 'app-w-api-user-form',
    templateUrl: './api-user-form.c.html',
})
export class ApiUserFormC implements OnInit, OnDestroy {
    EGitSyncType = EGitSyncType;
    @Input() data: IFormDataInstance<IApiUser>;

    loading = { form: false };
    EFormMode = EFormMode;
    form: FormGroup;
    subscriptions: ISubscription[] = [];
    connectionStringSecrets: IBaseDropdown[] = [];
    /** An API user made before passwords had to be in the secret : it signs in with the password it holds, until a save names a key. */
    holdsOldPassword = false;

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private apiUserS: ApiUserS,
        private generalS: GeneralCS,
        private instanceS: InstanceS,
        private eventCenterS: EventCenterS,
        private secretS: SecretS,
        public constantsS: ConstantsS,
        public authCS: AuthCS<IUser>,
    ) {
    }

    ngOnInit(): void {
        this.createForm();
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            this.form.enable();
            this.holdsOldPassword = false;
            await this.loadConnectionStringFromSecret();
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE) {
                const res = await this.apiUserS.getById<IApiUser>(this.data.formData._id).toPromise();
                this.form.reset();
                this.form.patchValue(res.data);
                this.holdsOldPassword = !res.data.apiUserPasswordPath;
            } else if (data.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                const res = await this.apiUserS.getById<IApiUser>(this.data.formData._id).toPromise();
                this.form.reset();
                this.form.patchValue(res.data);
                this.form.disable();
            } else if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
                this.form.reset();
            }
        }));

        // subscribe for secret related changes
        this.subscriptions.push(this.eventCenterS.headerC.dataSecretForm.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            if (data.action === EFormAction.UPDATED) {
                this.eventCenterS.headerC.secManFormC.hideModal();
                await this.loadConnectionStringFromSecret();
            }
        }));
    }

    createForm() {
        this.form = this.fb.group(<IApiUser_P>{
            name: <any>[null, [Validators.required]],
            username: <any>[null, [Validators.required]],
            apiUserPasswordPath: <any>[null, [Validators.required]],
        });
    }

    showModal() {
        $('#idApiUsersForm').modal('show');
    }

    hideModal() {
        $('#idApiUsersForm').modal('hide');
    }

    async openSecret() {
        this.eventCenterS.headerC.dataSecretForm.formData = await this.getDefaultSecret();
        this.eventCenterS.headerC.dataSecretForm.mode = EFormMode.EDIT;
        this.eventCenterS.headerC.dataSecretForm.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.eventCenterS.headerC.secManFormC.showModal();
        this.eventCenterS.headerC.secManFormC.zIndex = 1051;
    }

    async loadConnectionStringFromSecret() {
        try {
            const dropdownValuesArr: IBaseDropdown[] = <any>(await this.instanceS.getConnectionStringSecret().toPromise())?.data;
            this.connectionStringSecrets = dropdownValuesArr;
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to load connection string.');
        }
    }

    private async getDefaultSecret(): Promise<ISecret> {
        const query: IQueryFormat = {
            find: <ISecret_P>{
                user: <any>this.authCS.getUserId(),
                active: true,
                isDefault: true,
            },
        };
        return (await this.secretS.query<ISecret[]>(query).toPromise()).data?.[0];
    }

    async save() {
        const formData: IApiUser = this.form.getRawValue();
        formData.user = this.authCS.getUserId();
        try {
            this.loading.form = true;
            let res;
            if (!formData.apiUserPasswordPath) {
                this.loading.form = false;
                return this.ns.showError(this.constantsS.apiUser.passwordError);
            }
            if (this.data.mode === EFormMode.ADD) {
                res = await this.apiUserS.post<IApiUser>(formData).toPromise();
            } else if (this.data.mode === EFormMode.EDIT) {
                res = await this.apiUserS.put<IApiUser>(this.data.formData._id, formData, { select: IModelBaseProps._id }).toPromise();
            }

            if (this.data.mode === EFormMode.ADD) this.ns.showSuccess(this.constantsS.apiUser.addSuccess);
            else this.ns.showSuccess(this.constantsS.apiUser.editSuccess);
            this.data.eventChannel.emit({
                action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
            });
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save user info.');
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }

}
