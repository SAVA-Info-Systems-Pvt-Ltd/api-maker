import { Component, Input, OnDestroy, OnInit } from '@angular/core';
import { EFormMode } from 'common/app/enums/EFormMode';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { EFormAction } from 'common/app/enums/EFormAction';
import { ISubscription } from 'rxjs-compat/Subscription';
import { GeneralCS } from 'common/app/services/general-c.s';
import { GroupS } from 'src/app/services/models/group.s';
import { IGroup, IGroup_P } from 'src/app/interfaces/shared/models/IGroup';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { IModelBaseProps } from '../../../../../../assets/schema-types/InterfaceProps';
import { AuthCS } from '../../../../../../../common/app/services/auth-c.s';
import { IUser } from '../../../../../interfaces/shared/models/IUser';
import { EGitSyncType } from 'src/app/enums/shared/git/EGitSyncType';

@Component({
    selector: 'app-w-groups-form',
    templateUrl: './groups-form.c.html',
})
export class GroupsFormC implements OnInit, OnDestroy {
    EGitSyncType = EGitSyncType;
    @Input() data: IFormDataInstance<IGroup>;

    loading = { form: false };
    EFormMode = EFormMode;
    form: FormGroup;
    subscriptions: ISubscription[] = [];

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private groupS: GroupS,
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
                const res = await this.groupS.getById<IGroup>(this.data.formData._id).toPromise();
                this.form.reset();
                this.form.patchValue(res.data);
            } else if (data.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                const res = await this.groupS.getById<IGroup>(this.data.formData._id).toPromise();
                this.form.reset();
                this.form.patchValue(res.data);
                this.form.disable();
            } else if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
                this.form.reset();
            }
        }));
    }

    createForm() {
        this.form = this.fb.group(<IGroup_P>{
            name: <any>[null, [Validators.required]],
        });
    }

    showModal() {
        $('#idGroupsForm').modal('show');
    }

    hideModal() {
        $('#idGroupsForm').modal('hide');
    }

    async save() {
        const formData: IGroup = this.form.getRawValue();
        let fun: IGroup;
        if (this.data.formData && this.data.formData._id) fun = <any>(await this.groupS.getById(this.data.formData._id).toPromise()).data;
        else fun = <any>{};

        const saveMe = Object.assign({}, fun, formData);
        saveMe.user = this.authCS.getUserId();

        try {
            this.loading.form = true;

            let res;
            if (this.data.mode === EFormMode.ADD) res = await this.groupS.post<IGroup>(saveMe).toPromise();
            else if (this.data.mode === EFormMode.EDIT) res = await this.groupS.put<IGroup>(this.data.formData._id, saveMe, { select: IModelBaseProps._id }).toPromise();

            if (this.data.mode === EFormMode.ADD) this.ns.showSuccess(this.constantsS.group.addSuccess);
            else this.ns.showSuccess(this.constantsS.group.editSuccess);
            this.data.eventChannel.emit({
                action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
            });
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save group.');
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
