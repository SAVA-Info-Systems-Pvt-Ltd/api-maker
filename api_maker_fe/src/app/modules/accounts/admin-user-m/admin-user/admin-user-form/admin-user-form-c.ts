import { Component, Input, OnDestroy, OnInit } from '@angular/core';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ISubscription } from 'rxjs-compat/Subscription';
import { IUser, IUser_P } from 'src/app/interfaces/shared/models/IUser';
import { UserS } from 'src/app/services/models/user.s';
import { AuthCS } from '../../../../../../../common/app/services/auth-c.s';
import { ConstantsCS } from '../../../../../../../common/app/services/constants-c.s';
import { IModelBaseProps } from '../../../../../../assets/schema-types/InterfaceProps';
import { EUserType } from '../../../../../enums/shared/EUserType';

@Component({
    selector: 'app-w-admin-user-form',
    templateUrl: './admin-user-form-c.html',
})
export class AdminUserFormC implements OnInit, OnDestroy {
    @Input() data: IFormDataInstance<IUser>;

    loading = { form: false };
    EFormMode = EFormMode;
    form: FormGroup;
    subscriptions: ISubscription[] = [];

    /** Toggles the password field between masked and plain text. */
    showPassword = false;

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private userS: UserS,
        private generalS: GeneralCS,
        public constantsCS: ConstantsCS,
        private authCS: AuthCS<IUser>,
    ) {
    }

    ngOnInit(): void {
        this.createForm();
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            this.form.enable();
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE) {
                const res = await this.userS.getById<IUser>(this.data.formData._id).toPromise();
                this.form.reset();
                this.form.patchValue(res.data);
                this.form.get('password').setValidators([]);
                this.form.get('password').updateValueAndValidity();
            } else if (data.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                const res = await this.userS.getById<IUser>(this.data.formData._id).toPromise();
                this.form.reset();
                this.form.patchValue(res.data);
                this.form.disable();
            } else if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
                this.form.reset();
                this.form.get('active').setValue(true);
                this.form.get('insertDefaultData').setValue(true);
                this.form.get('password').setValidators([Validators.required, Validators.minLength(4), Validators.maxLength(40)]);
                this.form.get('password').updateValueAndValidity();
            }
        }));
    }

    createForm() {
        this.form = this.fb.group(<IUser_P>{
            name: <any>[null, [Validators.required]],
            email: <any>[null, [Validators.required, Validators.email]],
            apiPath: <any>[null, [Validators.required, Validators.minLength(3), Validators.maxLength(25), Validators.pattern('[a-z0-9_-]*')]],
            password: <any>[null, []],
            active: <any>[true, []],
            // a new account only : its sample custom APIs, schemas, migration scripts… (the default secret, group and API user are always made)
            insertDefaultData: <any>[true, []],
        });
    }

    /** The API path of a saved account was retyped into another one : every API URL of the account moves with it. */
    get isApiPathChanged(): boolean {
        const control = this.form.get('apiPath');
        return this.data.mode === EFormMode.EDIT && control.dirty && !!this.data.formData?.apiPath && control.value !== this.data.formData.apiPath;
    }

    showModal() {
        this.showPassword = false;
        $('#idAMUsersForm').modal('show');
    }

    hideModal() {
        $('#idAMUsersForm').modal('hide');
    }

    async save() {
        const formData: IUser = this.form.getRawValue();
        formData.user = <any>this.authCS.getUserId();
        formData.userType = EUserType.ADMIN;
        try {
            this.loading.form = true;

            let res;
            if (this.data.mode === EFormMode.ADD) {
                res = await this.userS.post<IUser>(formData).toPromise();
                this.ns.showSuccess(this.constantsCS.user.addSuccess);
            } else if (this.data.mode === EFormMode.EDIT) {
                delete formData.insertDefaultData;
                if (this.data.formData._id) {
                    formData.userType = this.data.formData.userType;
                    const pass = this.form.get('password').value;
                    if (!pass) delete formData.password;
                }
                res = await this.userS.put<IUser>(this.data.formData._id, formData, { select: IModelBaseProps._id }).toPromise();
                this.ns.showSuccess(this.constantsCS.user.editSuccess);
            }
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
