import { ChangeDetectorRef, Component, EventEmitter, OnDestroy, OnInit } from '@angular/core';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { EFormAction } from 'common/app/enums/EFormAction';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EFormMode } from '../../../../../common/app/enums/EFormMode';
import { AuthCS } from '../../../../../common/app/services/auth-c.s';
import { EventCenterCS } from '../../../../../common/app/services/event-center-c.s';
import { ILocalClientSyncTokensProps, IModelBaseProps } from '../../../../assets/schema-types/InterfaceProps';
import { EUserType } from '../../../enums/shared/EUserType';
import { ConstantsS } from '../../../services/utils/constants.s';
import { ConfirmationService } from 'primeng/api';
import { ILocalClientSyncTokens, ILocalClientSyncTokens_P } from '../../../interfaces/shared/models/ILocalClientSyncTokens';
import { LocalClientSyncTokenS } from '../../../services/models/local-client-sync-token-s';
import { IAPIResponse } from '../../../../assets/schema-types/types';
import { environment } from '../../../../environments/environment';
import { IUser } from '../../../interfaces/shared/models/IUser';

@Component({
    selector: 'app-local-client-sync-token',
    templateUrl: './local-client-sync-token.c.html',
    styleUrls: ['./local-client-sync-token.c.scss'],
})
export class LocalClientSyncTokenC implements OnInit, OnDestroy {
    loading = { form: false };
    form: FormGroup;
    subscriptions: ISubscription[] = [];
    dataOriginal: ILocalClientSyncTokens;

    // enums
    EUserType = EUserType;

    data: IFormDataInstance<ILocalClientSyncTokens> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    /** The token which was just generated : the only moment it is readable, the server never sends it back. */
    freshToken: string = null;
    wsURL: string;
    adminPath: string;

    readonly hiddenToken = '••••••••••-••••••••••-••••••••••-••••••••••';
    readonly tokenPlaceholder = '<your sync token>';
    /** What was just copied ('token', 'file', 'ws', 'path', 'start', 'test', 'security') : its button shows a tick for a moment. */
    copied: string = null;
    copiedTimer: any;

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private localClientSyncTokenC: LocalClientSyncTokenS,
        private generalS: GeneralCS,
        private authCS: AuthCS<ILocalClientSyncTokens>,
        public eventCenterCS: EventCenterCS,
        private notificationS: NotificationCS,
        public constantsS: ConstantsS,
        private confirmationService: ConfirmationService,
        private cd: ChangeDetectorRef,
    ) {
    }

    get hasToken(): boolean {
        return !!this.dataOriginal?._id;
    }

    get heroTitle(): string {
        if (this.freshToken) return 'New sync token generated';
        return this.hasToken ? 'A sync token is active' : 'No sync token yet';
    }

    get heroSub(): string {
        if (this.freshToken) return 'It works from now on. Put it in the config file of your local client.';
        if (this.hasToken) return 'The local client which holds it can sync your files with this account.';
        return 'Generate one to let the local client sync the files on your computer with this account.';
    }

    /** local-client.config.js, ready to save : see local-client-sample.config.js of the Git repository. */
    get configFile(): string {
        return [
            'module.exports = () => {',
            '    return {',
            `        webSocketURL: '${this.wsURL || ''}',`,
            `        syncToken: '${this.freshToken || this.tokenPlaceholder}',`,
            `        adminUserPath: '${this.adminPath || ''}',`,
            '    };',
            '};',
            '',
        ].join('\n');
    }

    ngOnInit(): void {
        this.createForm();
        this.subscriptions.push(this.eventCenterCS.localClientSyncToken.subscribe(async (data: IEventData) => {
            if (!data) return;
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE) {
                this.form.reset();
                this.adminPath = (<IUser><any>this.authCS.gUser)?.apiPath;
                await this.fillTokenDetailsInForm();
                this.showModal();
            }
        }));
        this.wsURL = environment.WS_HOST_PORT;
        this.adminPath = (<IUser><any>this.authCS.gUser)?.apiPath;
    }

    createForm() {
        this.form = this.fb.group(<ILocalClientSyncTokens_P>{
            syncToken: <any>[null, [Validators.required]],
        });
    }

    async copy() {
        await this.copyText(this.freshToken, 'token');
    }

    async copyText(value: string, what: string) {
        if (!value) return;
        const ok = await this.generalS.copyToClipboard(value);
        if (ok) {
            this.notificationS.showSuccess('Copied to clipboard.');
            this.copied = what;
            clearTimeout(this.copiedTimer);
            this.copiedTimer = setTimeout(() => {
                this.copied = null;
            }, 1500);
        } else this.notificationS.showError('Unable to copy to clipboard.');
    }

    generateNewToken() {
        this.confirmationService.confirm({
            message: this.constantsS.localClientSyncToken.generateConfirm(!!this.dataOriginal?._id),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                const part1 = this.generalS.getRandomString(10);
                const part2 = this.generalS.getRandomString(10);
                const part3 = this.generalS.getRandomString(10);
                const part4 = this.generalS.getRandomString(10);
                const finalStr = `${part1}-${part2}-${part3}-${part4}`;
                this.form.get(ILocalClientSyncTokensProps.syncToken).setValue(finalStr);

                // Only a token which the server holds is shown : a failed save leaves the window as it was.
                const isSaved = await this.save();
                this.freshToken = isSaved ? finalStr : null;
            },
        });
    }

    removeToken() {
        this.confirmationService.confirm({
            message: this.constantsS.localClientSyncToken.removeConfirm,
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                try {
                    this.loading.form = true;
                    await this.localClientSyncTokenC.permanentDelete<ILocalClientSyncTokens>(this.dataOriginal._id).toPromise();
                    this.ns.showSuccess('Local sync token removed successfully.');
                    this.form.reset();
                    this.dataOriginal = null;
                    this.freshToken = null;
                    this.loading.form = false;
                } catch (e) {
                    this.loading.form = false;
                    this.ns.showErrorFromResponse(e.error || e, 'Unable to remove the sync token.');
                }
            },
        });
    }

    async save(): Promise<boolean> {
        const formData: ILocalClientSyncTokens = this.form.getRawValue();
        formData._id = this.dataOriginal?._id;
        formData.user = this.authCS.gUser._id;
        formData.active = true;

        try {
            this.loading.form = true;
            let res: IAPIResponse<ILocalClientSyncTokens>;
            if (formData._id) {
                res = await this.localClientSyncTokenC.put<ILocalClientSyncTokens>(formData._id, formData, { select: IModelBaseProps._id }).toPromise();
            } else {
                res = await this.localClientSyncTokenC.post<ILocalClientSyncTokens>(formData).toPromise();
            }
            if (res) {
                this.ns.showSuccess('New token generated successfully.');
                this.dataOriginal = res.data;
            }
            this.loading.form = false;
            return !!res;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save the sync token.');
            return false;
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
        clearTimeout(this.copiedTimer);
    }

    showModal() {
        $('#idLocalClientSyncTokenForm').modal('show');
        this.freshToken = null;
    }

    hideModal() {
        $('#idLocalClientSyncTokenForm').modal('hide');
    }

    async fillTokenDetailsInForm() {
        try {
            this.loading.form = true;
            this.form.reset();
            const dataArr: ILocalClientSyncTokens[] = <any>(await this.localClientSyncTokenC.query<ILocalClientSyncTokens>({
                find: <ILocalClientSyncTokens_P>{
                    user: this.authCS.gUser._id,
                    active: true,
                },
                limit: 1,
            }).toPromise()).data;
            this.dataOriginal = dataArr[0];
            if (this.dataOriginal?._id) this.dataOriginal.syncToken = `xxxxxxxxxx-xxxxxxxxxx-xxxxxxxxxx-xxxxxxxxxx`;
            this.form.patchValue(dataArr[0]);
            this.loading.form = false;
        } catch (e) {
            console.log(e);
            this.loading.form = false;
        }
    }
}
