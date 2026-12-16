import { Component, OnDestroy, OnInit } from '@angular/core';
import { DomSanitizer, SafeHtml } from '@angular/platform-browser';
import { EFormAction } from 'common/app/enums/EFormAction';
import { IEventData } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ISubscription } from 'rxjs-compat/Subscription';
import { IMfaStatusResponse, ITotpSetupResponse } from 'src/app/interfaces/shared/models/IMfa';
import { IUser } from 'src/app/interfaces/shared/models/IUser';
import { MfaS } from 'src/app/services/models/mfa.s';
import { AuthCS } from '../../../../../common/app/services/auth-c.s';
import { EventCenterCS } from '../../../../../common/app/services/event-center-c.s';

/**
 * "My Security" — the signed-in user's own view of their second factor.
 *
 * Lets them link or unlink an authenticator app and mint a fresh batch of recovery codes.
 * Deliberately read-only about policy: what the root user enforces is shown as status, never
 * as something this screen can switch off.
 */
@Component({
    selector: 'app-mfa-settings',
    templateUrl: './mfa-settings.c.html',
    styleUrls: ['./mfa-settings.c.scss'],
})
export class MfaSettingsC implements OnInit, OnDestroy {
    loading = {
        form: false,
        action: false,
    };

    subscriptions: ISubscription[] = [];

    status: IMfaStatusResponse;

    // Authenticator enrolment, held in memory until the user proves a code.
    totpSetup: ITotpSetupResponse;
    totpQrSvg: SafeHtml;
    totpCode = '';
    showTotpSecret = false;

    // Confirmation code for unlinking.
    disableCode = '';
    showDisableConfirm = false;

    // Freshly minted codes, shown once.
    recoveryCodes: string[] = null;

    constructor(
        private mfaS: MfaS,
        private ns: NotificationCS,
        private generalS: GeneralCS,
        private authCS: AuthCS<IUser>,
        private sanitizer: DomSanitizer,
        public eventCenterCS: EventCenterCS,
    ) {
    }

    ngOnInit() {
        this.subscriptions.push(this.eventCenterCS.mfaSettings.subscribe(async (data: IEventData) => {
            if (!data) return;
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE) {
                this.resetTransientState();
                await this.loadStatus();
                this.showModal();
            }
        }));
    }

    ngOnDestroy() {
        this.generalS.unsubscribe(this.subscriptions);
    }

    showModal() {
        $('#idMfaSettingsForm').modal('show');
    }

    hideModal() {
        $('#idMfaSettingsForm').modal('hide');
        this.resetTransientState();
    }

    /** Nothing sensitive should survive a close-and-reopen of the modal. */
    private resetTransientState() {
        this.totpSetup = null;
        this.totpQrSvg = null;
        this.totpCode = '';
        this.showTotpSecret = false;
        this.disableCode = '';
        this.showDisableConfirm = false;
        this.recoveryCodes = null;
    }

    async loadStatus() {
        try {
            this.loading.form = true;
            this.status = await this.mfaS.getStatus();
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to load your security settings.');
        }
    }

    get isRecoveryLow(): boolean {
        return !!this.status?.recoveryCodesEnabled && this.status.recoveryCodesRemaining > 0 && this.status.recoveryCodesRemaining <= 2;
    }

    get hasNoRecoveryCodes(): boolean {
        return !!this.status?.recoveryCodesEnabled && this.status.recoveryCodesRemaining === 0;
    }

    // <editor-fold desc="Plain language status">

    /** A factor only counts once the root user has switched it on for the whole deployment. */
    get anyFactorEnforced(): boolean {
        return !!this.status?.totpEnforced;
    }

    get postureLevel(): 'ok' | 'warn' | 'idle' {
        if (!this.anyFactorEnforced) return 'idle';
        if (this.status.totpEnforced && !this.status.totpEnabled) return 'warn';
        if (this.hasNoRecoveryCodes) return 'warn';
        return 'ok';
    }

    get postureIcon(): string {
        switch (this.postureLevel) {
        case 'ok':
            return 'fa-shield-alt text-success';
        case 'warn':
            return 'fa-exclamation-triangle text-warning';
        default:
            return 'fa-info-circle text-info';
        }
    }

    get postureTitle(): string {
        if (!this.anyFactorEnforced) return 'Password only at sign in';
        if (this.status.totpEnforced && !this.status.totpEnabled) return 'An authenticator app is required, but not linked yet';
        return 'Two step sign in is active';
    }

    get postureSub(): string {
        if (!this.anyFactorEnforced) {
            return this.status?.totpEnabled
                ? 'Your root user has not switched on a second factor yet. Your authenticator app is linked and waiting — it starts being asked for the moment they do.'
                : 'Your root user has not switched on a second factor for this deployment yet. Link an authenticator app below and it will be ready when they do.';
        }

        if (this.status.totpEnforced && !this.status.totpEnabled) {
            return 'Your next sign in would walk you through linking one. Doing it here instead takes a moment and keeps you in control.';
        }

        let text = 'After your password you are asked for a code from your authenticator app.';
        if (this.hasNoRecoveryCodes) text += ' No recovery codes are left — generate a set below before you need one.';
        return text;
    }

    get totpPolicyNote(): string {
        if (!this.status) return '';
        if (this.status.totpEnforced) {
            return this.status.totpEnabled
                ? 'Your linked app is asked for at every sign in.'
                : 'You will be asked to link an app at your next sign in.';
        }
        return this.status.totpEnabled
            ? 'Not switched on by your root user — your linked app stays ready for when it is.'
            : 'Not switched on by your root user.';
    }

    get recoveryCodesPolicyNote(): string {
        if (!this.status) return '';
        if (!this.status.recoveryCodesEnabled) return 'Turned off by your root user, so no break-glass codes exist.';
        if (this.hasNoRecoveryCodes) return 'None left on your account.';
        const count = this.status.recoveryCodesRemaining;
        return `${count} unused code${count === 1 ? '' : 's'} on your account.`;
    }

    // </editor-fold>

    // <editor-fold desc="Authenticator app">

    async startTotpSetup() {
        try {
            this.loading.action = true;
            this.totpSetup = await this.mfaS.setupTotp();
            // Markup comes from our own backend, so bypassing the sanitizer is safe here and
            // required — Angular would otherwise strip the <svg>/<path> elements.
            this.totpQrSvg = this.sanitizer.bypassSecurityTrustHtml(this.totpSetup.qrSvg);
            this.totpCode = '';
            this.loading.action = false;
        } catch (e) {
            this.loading.action = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to start authenticator setup.');
        }
    }

    cancelTotpSetup() {
        this.totpSetup = null;
        this.totpQrSvg = null;
        this.totpCode = '';
        this.showTotpSecret = false;
    }

    async confirmTotp() {
        if (!this.totpCode?.trim()) return this.ns.showError('Enter the 6 digit code from your authenticator app.');
        try {
            this.loading.action = true;
            const result = await this.mfaS.confirmTotp(this.totpSetup.secret, this.totpCode.trim());
            this.cancelTotpSetup();
            if (result?.recoveryCodes?.length) this.recoveryCodes = result.recoveryCodes;
            await this.loadStatus();
            this.ns.showSuccess('Authenticator app linked.');
            this.loading.action = false;
        } catch (e) {
            this.loading.action = false;
            this.totpCode = '';
            this.ns.showErrorFromResponse(e.error || e, 'Unable to confirm the code.');
        }
    }

    async disableTotp() {
        if (!this.disableCode?.trim()) return this.ns.showError('Enter a current code from your authenticator app to confirm.');
        try {
            this.loading.action = true;
            await this.mfaS.disableTotp(this.disableCode.trim());
            this.disableCode = '';
            this.showDisableConfirm = false;
            await this.loadStatus();
            this.ns.showSuccess('Authenticator app unlinked.');
            this.loading.action = false;
        } catch (e) {
            this.loading.action = false;
            this.disableCode = '';
            this.ns.showErrorFromResponse(e.error || e, 'Unable to unlink the authenticator app.');
        }
    }

    async copyTotpSecret() {
        await navigator.clipboard.writeText(this.totpSetup.secret);
        this.ns.showSuccess('Secret copied to clipboard.');
    }

    get formattedTotpSecret(): string {
        return (this.totpSetup?.secret || '').replace(/(.{4})/g, '$1 ').trim();
    }

    // </editor-fold>

    // <editor-fold desc="Recovery codes">

    async regenerateRecoveryCodes() {
        try {
            this.loading.action = true;
            const result = await this.mfaS.regenerateRecoveryCodes();
            this.recoveryCodes = result.recoveryCodes;
            await this.loadStatus();
            this.ns.showSuccess('New recovery codes generated. Older codes no longer work.');
            this.loading.action = false;
        } catch (e) {
            this.loading.action = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to generate recovery codes.');
        }
    }

    async copyRecoveryCodes() {
        await navigator.clipboard.writeText(this.recoveryCodes.join('\n'));
        this.ns.showSuccess('Recovery codes copied to clipboard.');
    }

    downloadRecoveryCodes() {
        const content = [
            'Recovery codes',
            `Account: ${this.status?.email || ''}`,
            `Generated: ${new Date().toISOString()}`,
            '',
            'Each code works once. Keep them somewhere you can reach without this account.',
            '',
            ...this.recoveryCodes,
        ].join('\n');

        const url = URL.createObjectURL(new Blob([content], { type: 'text/plain' }));
        const link = document.createElement('a');
        link.href = url;
        link.download = 'recovery-codes.txt';
        link.click();
        URL.revokeObjectURL(url);
    }

    dismissRecoveryCodes() {
        this.recoveryCodes = null;
    }

    // </editor-fold>
}
