import { Component, OnInit, ViewChild } from '@angular/core';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { EFormMode } from '../../../../../../common/app/enums/EFormMode';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { ConstantsCS } from '../../../../../../common/app/services/constants-c.s';
import { GeneralCS } from '../../../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../../../common/app/services/notification-c.s';
import { environment } from '../../../../../environments/environment';
import { EModelApiPaths } from '../../../../enums/shared/EAPIId';
import { IHookAllowedIP } from '../../../../interfaces/shared/models/IDeploymentHooks';
import { IEngineHook, IEngineHook_P } from '../../../../interfaces/shared/models/IEngineHook';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { EngineHooksS } from '../../../../services/models/engine-hooks.s';
import { AddIpModelC } from '../../../../shared/c/deployment-hooks-form/add-ip-model/add-ip-model.c';

/** The dialog of an engine webhook : the deployment hooks' one, for what upgrades or downgrades the engine. */
@Component({
    selector: 'app-engine-hook-form',
    templateUrl: './engine-hook-form.c.html',
})
export class EngineHookFormC implements OnInit {
    loading = { form: false };
    form: FormGroup;
    mode: string = EFormMode.ADD;
    EFormMode = EFormMode;
    private formData: IEngineHook = <any>{};
    private callback: (saved: boolean) => void;
    /** Whether the field of the secret is there : a saved secret can only be replaced. */
    showSecretField = false;
    showSecret = false;
    allowedIPs: IHookAllowedIP[] = [];
    /** The address was just copied : its button shows a tick for a moment. */
    copied = false;

    /** What the backend accepts for the address and the access token (nameAlphaNumUnderscore). */
    private readonly namePattern = /^[a-zA-Z0-9_]+$/;

    @ViewChild('addIpModelC') addIpModelC: AddIpModelC;

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private generalS: GeneralCS,
        private authCS: AuthCS<IUser>,
        private constantsCS: ConstantsCS,
        private engineHooksS: EngineHooksS,
    ) {
    }

    ngOnInit(): void {
        this.form = this.fb.group(<IEngineHook_P>{
            name: <any>[null, [Validators.required]],
            hookUrl: <any>[null, [Validators.required, Validators.pattern(this.namePattern)]],
            hookAccessToken: <any>[null, [Validators.required, Validators.pattern(this.namePattern)]],
            hookSecret: <any>[null, [Validators.required]],
            allowDowngrade: <any>[true, []],
            active: <any>[true, []],
        });
    }

    /** The address a pipeline calls. */
    get address(): string {
        return `${environment.BE_HOST_PORT}${EModelApiPaths.API}${EModelApiPaths.SITES}/engine-update/${this.authCS.getUserPath()}/${this.form.get('hookUrl').value || ''}`;
    }

    async copyAddress() {
        this.copied = await this.generalS.copyToClipboard(this.address);
        setTimeout(() => (this.copied = false), 1500);
    }

    showModal(hook: IEngineHook, mode: string, callback: (saved: boolean) => void) {
        this.mode = mode;
        this.callback = callback;
        this.showSecret = false;
        this.form.reset();
        const secret = this.form.get('hookSecret');
        if (mode === EFormMode.EDIT) {
            this.formData = hook;
            this.form.patchValue({
                ...hook,
                allowDowngrade: hook.allowDowngrade !== false,
                active: hook.active !== false,
            });
            this.allowedIPs = [...(hook.allowedIPs || [])];
            this.showSecretField = false;
            secret.setValidators([]);
        } else {
            this.formData = <any>{};
            this.form.patchValue({
                hookUrl: this.generalS.getRandomStringWithCapitals(32),
                hookAccessToken: this.generalS.getRandomStringWithCapitals(32),
                hookSecret: this.generalS.getRandomStringWithCapitals(32),
                allowDowngrade: true,
                active: true,
            });
            this.allowedIPs = [];
            this.showSecretField = true;
            secret.setValidators([Validators.required]);
        }
        secret.updateValueAndValidity();
        $('#idEngineHookForm').modal('show');
    }

    hideModal() {
        $('#idEngineHookForm').modal('hide');
    }

    addIP() {
        this.addIpModelC.showModal((added: boolean, allowed: IHookAllowedIP) => {
            if (added) this.allowedIPs = [...this.allowedIPs, allowed];
        });
    }

    removeIP(allowed: IHookAllowedIP) {
        this.allowedIPs = this.allowedIPs.filter(other => other._id !== allowed._id);
    }

    async save() {
        if (this.form.invalid) {
            this.form.markAllAsTouched();
            return;
        }
        const hook: IEngineHook = this.form.getRawValue();
        hook.user = this.authCS.getUserId();
        hook.allowedIPs = this.allowedIPs;
        if (!hook.hookSecret) delete hook.hookSecret;
        this.loading.form = true;
        try {
            if (this.mode === EFormMode.EDIT) {
                await this.engineHooksS.put<IEngineHook>(this.formData._id, hook, { select: '_id' }).toPromise();
                this.ns.showSuccess(this.constantsCS.engineHooks.editSuccess);
            } else {
                await this.engineHooksS.post<IEngineHook>(hook).toPromise();
                this.ns.showSuccess(this.constantsCS.engineHooks.addSuccess);
            }
            this.hideModal();
            this.callback(true);
        } catch (e) {
            // The dialog stays open : what was typed (and the random values) can be corrected and saved again.
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save the engine webhook.');
        }
        this.loading.form = false;
    }
}
