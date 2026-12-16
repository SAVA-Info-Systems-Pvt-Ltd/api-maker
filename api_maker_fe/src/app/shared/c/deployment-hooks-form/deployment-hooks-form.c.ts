import { Component, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EFormMode } from '../../../../../common/app/enums/EFormMode';
import { AuthCS } from '../../../../../common/app/services/auth-c.s';
import { ConstantsCS } from '../../../../../common/app/services/constants-c.s';
import { EventCenterCS } from '../../../../../common/app/services/event-center-c.s';
import { GeneralCS } from '../../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../../common/app/services/notification-c.s';
import { IModelBaseProps } from '../../../../assets/schema-types/InterfaceProps';
import { environment } from '../../../../environments/environment';
import { EAPIId, EModelApiPaths } from '../../../enums/shared/EAPIId';
import { IDeploymentHooks, IDeploymentHooks_P, IHookAllowedIP } from '../../../interfaces/shared/models/IDeploymentHooks';
import { IUser } from '../../../interfaces/shared/models/IUser';
import { DeploymentHooksS } from '../../../services/models/deployment-hooks-s';
import { hookAddress, hostGuides, IHostGuide } from '../../../modules/utility/cicd/cicd-logic';
import { AddIpModelC } from './add-ip-model/add-ip-model.c';
import { RecentHitsFromIpsModelC } from './hook-allowed-ip-model/recent-hits-from-ips-model.c';

@Component({
    selector: 'app-deployment-hooks-form',
    templateUrl: './deployment-hooks-form.c.html',
    styleUrls: ['./deployment-hooks-form.c.scss'],
})
export class DeploymentHooksFormC implements OnInit, OnDestroy {
    loading = { form: false };
    form: FormGroup;
    subscriptions: ISubscription[] = [];
    mode: string = EFormMode.ADD;
    EFormMode = EFormMode;
    formData: IDeploymentHooks = <any>{};
    callback: Function;
    showPassField: boolean = false;
    gridKey = IModelBaseProps._id;
    allowedIPs: IHookAllowedIP[] = [];
    selectedAllowedIPs: string[] = [];
    public showPassword: boolean;
    BE_HOST_PORT = environment.BE_HOST_PORT;
    URL_PART = '';
    /** The address was just copied : its button shows a tick for a moment. */
    copied = false;
    /** The Git host whose steps show. */
    guideTab = 'github';

    @ViewChild('recentHitsFromIPsModelC') hookAllowedIpModelC: RecentHitsFromIpsModelC;
    @ViewChild('addIpModelC') addIpModelC: AddIpModelC;

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        public generalS: GeneralCS,
        public authCS: AuthCS<IUser>,
        public eventCenterCS: EventCenterCS,
        public constantsCS: ConstantsCS,
        private deploymentHooksS: DeploymentHooksS,
    ) {
    }

    ngOnInit(): void {
        this.URL_PART = EModelApiPaths.API + EModelApiPaths.SITES + '/deploy/' + this.authCS.getUserPath();
        this.createForm();

        $(document).ready(function() {
            $('#show_hide_password a').on('click', function(event) {
                event.preventDefault();
                if ($('#show_hide_password input').attr('type') === 'text') {
                    $('#show_hide_password input').attr('type', 'password');
                    $('#show_hide_password i').addClass('fa-eye-slash');
                    $('#show_hide_password i').removeClass('fa-eye');
                } else if ($('#show_hide_password input').attr('type') === 'password') {
                    $('#show_hide_password input').attr('type', 'text');
                    $('#show_hide_password i').removeClass('fa-eye-slash');
                    $('#show_hide_password i').addClass('fa-eye');
                }
            });
        });
    }

    /** What the backend accepts for the hook url and the access token (nameAlphaNumUnderscore). */
    namePattern = /^[a-zA-Z0-9_]+$/;

    createForm() {
        this.form = this.fb.group(<IDeploymentHooks_P>{
            hookUrl: <any>[null, [Validators.required, Validators.pattern(this.namePattern)]],
            hookAccessToken: <any>[null, [Validators.required, Validators.pattern(this.namePattern)]],
            hookSecret: <any>[null, [Validators.required]],
            active: <any>[true, [Validators.required]],
        });
    }

    /** The address a Git host calls : the secret goes in its own field there, never in the address. */
    get hostAddress(): string {
        return hookAddress(this.BE_HOST_PORT, this.authCS.getUserPath(), this.form.get('hookUrl').value || '', this.form.get('hookAccessToken').value || '', false);
    }

    /** How each Git host is set up to call this hook : made again only when the address changes. */
    private guidesOf = { address: '', guides: <IHostGuide[]>[] };

    get guides(): IHostGuide[] {
        const address = this.hostAddress;
        if (this.guidesOf.address !== address || !this.guidesOf.guides.length) this.guidesOf = { address, guides: hostGuides(address) };
        return this.guidesOf.guides;
    }

    get guide(): IHostGuide {
        return this.guides.find((one) => one.id === this.guideTab) || this.guides[0];
    }

    trackGuide(_: number, guide: IHostGuide) {
        return guide.id;
    }

    /** The address another CI calls : the caller puts its secret and its branch in the place of the two placeholders. */
    get finalUrl(): string {
        return this.BE_HOST_PORT + this.URL_PART + '/' + (this.form.get('hookUrl').value || '') + '?token=' + (this.form.get('hookAccessToken').value || '')
            + '&branch=DEPLOY_FROM_BRANCH' + '&secret=YOUR_SECRET_VALUE';
    }

    async copyFinalUrl() {
        this.copied = await this.generalS.copyToClipboard(this.finalUrl);
        setTimeout(() => (this.copied = false), 1500);
    }

    /** Opens the dialog. */
    async showModal(formData: IDeploymentHooks, mode: string, callback: any) {
        this.mode = mode;
        this.showPassword = false;
        this.guideTab = 'github';
        if (this.mode === EFormMode.EDIT) {
            this.formData = formData;
            this.form.reset();
            this.form.patchValue(this.formData);
            this.showPassField = false;
            this.form.get('hookSecret').setValidators([]);
            this.form.get('hookSecret').updateValueAndValidity();
            this.allowedIPs = formData.allowedIPs;
        }
        if (this.mode === EFormMode.ADD) {
            this.showPassField = true;
            this.formData = <any>{};
            this.form.reset();
            this.form.get('hookUrl').setValue(`${this.generalS.getRandomStringWithCapitals(32)}`);
            this.form.get('hookAccessToken').setValue(`${this.generalS.getRandomStringWithCapitals(32)}`);
            this.form.get('hookSecret').setValue(`${this.generalS.getRandomStringWithCapitals(32)}`);
            this.form.get('active').setValue(true);
            this.allowedIPs = [];
        }
        $('#idDeploymentHookForm').modal('show');
        this.callback = callback;
    }

    hideModal() {
        $('#idDeploymentHookForm').modal('hide');
    }

    async save() {
        const formData: IDeploymentHooks = this.form.getRawValue();
        formData.user = <any>this.authCS.getUserId();
        formData.allowedIPs = this.allowedIPs;
        try {
            this.loading.form = true;

            if (this.form.get('hookUrl').hasError('pattern') || this.form.get('hookAccessToken').hasError('pattern')) {
                this.form.markAllAsTouched();
                this.ns.showWarning(`Hook URL and access token take letters, digits and _ only.`);
                this.loading.form = false;
                return;
            }

            if (this.mode === EFormMode.ADD) {
                if (!formData.hookUrl || !(formData.hookAccessToken || '').trim() || !(formData.hookSecret || '').trim()) {
                    this.ns.showWarning(`Please provide all fields.`);
                    this.loading.form = false;
                    return;
                }
            }

            const pass = this.form.get('hookSecret').value;
            if (pass) {
                formData.hookSecret = pass;
            } else delete formData.hookSecret;

            if (this.mode === EFormMode.EDIT) {
                if (!formData.hookUrl || !(formData.hookAccessToken || '').trim()) {
                    this.ns.showWarning(`Please provide all fields.`);
                    this.loading.form = false;
                    return;
                }
                const res = await this.deploymentHooksS.put<IDeploymentHooks>(this.formData._id, formData, { select: IModelBaseProps._id }).toPromise();
                if (res) this.ns.showSuccess(this.constantsCS.deploymentHooks.editSuccess);
            }

            if (this.mode === EFormMode.ADD) {
                const res = await this.deploymentHooksS.post<IDeploymentHooks>(formData).toPromise();
                if (res) this.ns.showSuccess(this.constantsCS.deploymentHooks.addSuccess);
            }
            this.hideModal();
            this.callback(true);
            this.loading.form = false;
        } catch (e) {
            // this.lastAddFundError = e.error;
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save data.');
            this.callback(false);
            // The dialog stays open : what was typed (and the three random values) can be corrected and saved again.
        }
    }

    openModalRecentHItsFromIPs() {
        this.hookAllowedIpModelC.showModal(this.mode, async (success: boolean) => {
            // if (success) console.log(success);
        });
    }

    addIP() {
        if (!this.allowedIPs?.length) this.allowedIPs = [];
        this.addIpModelC.showModal((success: boolean, dataItem: IHookAllowedIP) => {
            if (success) this.allowedIPs.push(dataItem);
        });
    }

    removeIP(event: any, dataItem: IHookAllowedIP) {
        this.allowedIPs.splice(this.allowedIPs.findIndex((a: any) => a._id === dataItem._id), 1);
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
