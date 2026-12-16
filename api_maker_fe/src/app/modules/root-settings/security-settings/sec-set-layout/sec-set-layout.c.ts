import { Component, OnInit } from '@angular/core';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { GeneralCS } from '../../../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../../../common/app/services/notification-c.s';
import { IRootUserSettings, IRootUserSettings_P } from '../../../../interfaces/shared/models/IRootUserSettings';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { RootUserSettingsS } from '../../../../services/models/rootUserSettings.s';

/**
 * Root Settings → Security.
 *
 * The login policy that decides which second factor every user in this deployment has to prove : the code of an
 * authenticator app, and the recovery codes.
 */
@Component({
    selector: 'app-sec-set-layout',
    templateUrl: './sec-set-layout.c.html',
    styleUrls: ['./sec-set-layout.c.scss'],
})
export class SecSetLayoutC implements OnInit {
    form: FormGroup;
    loading = {
        form: false,
        test: false,
    };

    constructor(
        private fb: FormBuilder,
        public authCS: AuthCS<IUser>,
        private rootUserSettingsS: RootUserSettingsS,
        private generalS: GeneralCS,
        private ns: NotificationCS,
    ) {
    }

    async ngOnInit() {
        this.generalS.setNewTitle('Security Settings');
        this.createForm();
        await this.loadData();
    }

    createForm() {
        this.form = this.fb.group(<IRootUserSettings_P>{
            // ==== Login policy ====
            totpLoginEnabled: <any>[false, []],
            recoveryCodesEnabled: <any>[true, []],
            mfaChallengeExpiresInSeconds: <any>[600, [Validators.min(120), Validators.max(3600)]],
            mfaMaxAttempts: <any>[5, [Validators.min(1), Validators.max(20)]],
            mfaRecoveryCodesCount: <any>[10, [Validators.min(5), Validators.max(20)]],
            mfaIssuerName: <any>['Admin Panel', []],
        });
    }

    async loadData() {
        try {
            this.loading.form = true;
            const data: IRootUserSettings = (await this.rootUserSettingsS.getRootUserSettings().toPromise()).data;
            this.form.patchValue(data);
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to load security settings.');
        }
    }

    get isAnyFactorEnabled(): boolean {
        return !!this.form?.get('totpLoginEnabled').value;
    }

    /**
     * Turning on a factor without recovery codes means a user who loses their phone has no way back in without a root
     * user editing the database.
     */
    get showRecoveryCodesWarning(): boolean {
        return this.isAnyFactorEnabled && !this.form?.get('recoveryCodesEnabled').value;
    }

    async update() {
        if (this.form.invalid) {
            this.form.markAllAsTouched();
            return this.ns.showError('Please correct the highlighted fields.');
        }
        try {
            this.loading.form = true;
            // The credential never crosses the wire in clear text : every request of the panel goes
            // inside its encrypted channel.
            const formData: IRootUserSettings = this.form.getRawValue();
            await this.rootUserSettingsS.saveRootUserSettings<any>(formData);
            this.loading.form = false;
            this.ns.showSuccess('Security settings saved.');
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save security settings.');
        }
    }
}
