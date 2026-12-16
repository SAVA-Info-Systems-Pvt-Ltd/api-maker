import { ChangeDetectorRef, Component, OnDestroy, OnInit } from '@angular/core';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { EQueryParam } from 'common/app/enums/EQueryParam';
import { IEventData } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { ISecret, ISecret_P, ISecret_S } from 'src/app/interfaces/shared/models/ISecret';
import { IEnvSecretCard } from 'src/app/interfaces/shared/models/IEnvSecrets';
import { EnvSecretsS } from 'src/app/services/models/env-secrets.s';
import { SecretS } from 'src/app/services/models/secret.s';
import { IQueryFormat } from 'src/assets/schema-types/types';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { ConstantsCS } from '../../../../../../common/app/services/constants-c.s';
import { EventCenterCS } from '../../../../../../common/app/services/event-center-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { ConstantsS } from '../../../../services/utils/constants.s';
import { EventCenterS } from '../../../../services/utils/event-center.s';

declare let moment: any;

@Component({
    selector: 'app-secret-man-w',
    templateUrl: './sec-man-w.c.html',
    styleUrls: ['./sec-man-w.c.scss'],
})
export class SecManWC implements OnInit, OnDestroy {
    loading = { grid: false };
    subscriptions: ISubscription[] = [];

    rows: ISecret[] = [];
    rowsMap: { [_id: string]: ISecret } = {};
    showAll: boolean = false;

    // Single-selected card id (drives the URL secret query-param that dependents read).
    selectedId: string = null;

    /** Read-only secrets : the environment of the server, and the project's when the account came from Supabase. */
    envCards: IEnvSecretCard[] = [];
    /** The read-only card whose values are shown under the cards. */
    openCard: IEnvSecretCard | null = null;
    gridKey = IModelBaseProps._id;

    constructor(
        private secretS: SecretS,
        private envSecretsS: EnvSecretsS,
        private generalCS: GeneralCS,
        private notificationS: NotificationCS,
        private confirmationService: ConfirmationService,
        private navigationCS: NavigationCS,
        private authCS: AuthCS<IUser>,
        public constantsCS: ConstantsCS,
        public eventCenterCS: EventCenterCS,
        public eventCenterS: EventCenterS,
        public constantsS: ConstantsS,
        private cd: ChangeDetectorRef,
        private generalS: GeneralCS,
    ) {
    }

    ngOnInit(): void {
        this.loadGridData();
        this.subscriptions.push(this.eventCenterS.headerC.dataSecretForm.eventChannel.subscribe((data: IEventData) => {
            if (data.action === EFormAction.SAVED) {
                this.eventCenterS.headerC.secManFormC.hideModal();
                this.loadGridData();
            } else if (data.action === EFormAction.UPDATED) {
                this.eventCenterS.headerC.secManFormC.hideModal();
                this.loadGridData();
            }
        }));
        this.generalS.setNewTitle('Secrets');
    }

    /** The read-only cards. A server which can not say them shows none : the secrets of the account stay. */
    async loadEnvCards() {
        try {
            const res = await this.envSecretsS.cards();
            this.envCards = res?.success ? res.data?.cards || [] : [];
        } catch (e) {
            this.envCards = [];
        }
        if (this.openCard) this.openCard = this.envCards.find((card) => card.key === this.openCard.key) || null;
        this.cd.detectChanges();
    }

    /** Opens the values of a read-only card, or closes them. */
    toggleCard(card: IEnvSecretCard) {
        this.openCard = this.openCard?.key === card.key ? null : card;
    }

    /** Copies the name of a read-only value : to write `getSecret('NAME')` with it. */
    copyName(name: string) {
        try {
            navigator.clipboard.writeText(name);
            this.notificationS.showSuccess(`${name} copied to clipboard.`);
        } catch (e) {
            this.notificationS.showError('Unable to copy the name.');
        }
    }

    loadGridData() {
        this.loadEnvCards();
        this.loading.grid = true;
        const query: IQueryFormat = {
            find: <ISecret_P>{
                user: <any>this.authCS.getUserId(),
                active: true,
            },
            select: <ISecret_S>{
                name: 1,
                active: 1,
                isDefault: 1,
            },
            sort: {
                name: 1,
            },
        };
        if (this.showAll) delete query.find.active;
        this.subscriptions.push(this.secretS.query<ISecret[]>(query).subscribe(async (res) => {
            if (res.success) {
                this.rows = res.data;
                this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
                // Drop the selection if the previously-selected secret no longer exists.
                if (this.selectedId && !this.rowsMap[this.selectedId]) this.selectedId = null;
            }
            const urlSecretId = this.navigationCS.getQueryParam(EQueryParam.secret);
            if (this.rowsMap[urlSecretId]) {
                this.selectedId = urlSecretId;
                await this.fillData();
            }
            this.generalS.setNewTitle('Secrets');
            this.loading.grid = false;
            this.cd.detectChanges();
        }));
    }

    add() {
        this.eventCenterS.headerC.dataSecretForm.formData = undefined;
        this.eventCenterS.headerC.dataSecretForm.mode = EFormMode.ADD;
        this.eventCenterS.headerC.dataSecretForm.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.eventCenterS.headerC.secManFormC.showModal();
    }

    view(secret: ISecret) {
        this.eventCenterS.headerC.dataSecretForm.formData = secret;
        this.eventCenterS.headerC.dataSecretForm.mode = EFormMode.VIEW;
        this.eventCenterS.headerC.dataSecretForm.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_VIEW_MODE });
        this.eventCenterS.headerC.secManFormC.showModal();
    }

    edit(secret: ISecret) {
        this.eventCenterS.headerC.dataSecretForm.formData = secret;
        this.eventCenterS.headerC.dataSecretForm.mode = EFormMode.EDIT;
        this.eventCenterS.headerC.dataSecretForm.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.eventCenterS.headerC.secManFormC.showModal();
    }

    async clone(secret: ISecret) {
        try {
            if (!secret) return;
            const secretObj: ISecret = (await this.secretS.getById<any>(secret._id).toPromise()).data;
            delete secretObj._id;
            delete secretObj.guid;
            delete secretObj.isDefault;

            secretObj.name = `${secretObj.name}-clone`;
            const res = await this.secretS.post<ISecret>(secretObj).toPromise();
            if (res.success) {
                this.notificationS.showSuccess(this.constantsS.secrets.cloneSuccess);
                this.loadGridData();
            } else this.notificationS.showErrorFromResponse(res, this.constantsS.secrets.cloneError);
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, this.constantsS.secrets.cloneError);
        }
    }

    async removePermanentDialog(secret: ISecret) {
        this.confirmationService.confirm({
            message: this.constantsCS.secret.removePermanentConfirm(secret?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent(secret);
            },
        });
    }

    async removePermanent(secret: ISecret) {
        this.loading.grid = true;
        try {
            const res = await this.secretS.permanentDelete<ISecret>(secret._id).toPromise();
            if (res.success) {
                this.notificationS.showSuccess(this.constantsCS.secret.removePermanent);
                if (this.selectedId === secret._id) this.selectedId = null; // clear selection if it was the removed one.
                this.loadGridData();
            }
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error, this.constantsCS.secret.removePermanentError);
        }
        this.loading.grid = false;
    }

    async resetDependents() {
        await this.navigationCS.setQueryParam(EQueryParam.secret, null);
    }

    /** Card click → toggle single selection and sync the URL secret query-param. */
    async secretSelected(secret: ISecret) {
        this.selectedId = this.selectedId === secret._id ? null : secret._id;
        await this.resetDependents();
        await this.fillData();
    }

    async fillData() {
        if (!this.selectedId) {
            await this.navigationCS.setQueryParam(EQueryParam.secret, '');
            return;
        }
        await this.navigationCS.setQueryParam(EQueryParam.secret, this.selectedId);
    }

    /** Copy a secret id to the clipboard with a confirmation toast. */
    copyId(secret: ISecret) {
        try {
            navigator.clipboard.writeText(secret._id);
            this.notificationS.showSuccess('Secret ID copied to clipboard.');
        } catch (e) {
            this.notificationS.showError('Unable to copy Secret ID.');
        }
    }

    ngOnDestroy(): void {
        this.generalCS.unsubscribe(this.subscriptions);
    }
}
