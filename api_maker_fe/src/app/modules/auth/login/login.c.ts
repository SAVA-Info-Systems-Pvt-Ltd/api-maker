import { Component, OnDestroy, OnInit } from '@angular/core';
import { UserS } from 'src/app/services/models/user.s';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ISubscription } from 'rxjs-compat/Subscription';
import { ActivatedRoute, Router } from '@angular/router';
import { GeneralCS } from 'common/app/services/general-c.s';
import { IUser, IUser_P } from 'src/app/interfaces/shared/models/IUser';
import { EUserType } from 'src/app/enums/shared/EUserType';
import { NavigationS } from 'src/app/services/utils/navigation.s';
import { AuthCS, SIGNED_OUT_NOTICE } from '../../../../../common/app/services/auth-c.s';
import { environment } from '../../../../environments/environment';
import { ThemeCS } from '../../../../../common/app/services/theme-c.s';
import { EThemeType } from '../../../../../common/app/enums/EThemeType';
import { EMfaMethod, EMfaStage } from 'src/app/enums/shared/EMfa';
import { IMfaChallengeResponse } from 'src/app/interfaces/shared/models/IMfa';
import { MfaS } from 'src/app/services/models/mfa.s';
import { DomSanitizer, SafeHtml } from '@angular/platform-browser';
import { IModelBaseProps } from '../../../../assets/schema-types/InterfaceProps';

/** What the login page says once a person chose its own password in place of the first one : it signs in with it. */
export const OWN_PASSWORD_SAVED = 'Your password is saved. Sign in with it.';

@Component({
    selector: 'app-login',
    templateUrl: './login.c.html',
    styleUrls: ['../styles/auth-styles.scss'],
})
export class LoginC implements OnInit, OnDestroy {
    form: FormGroup;
    subscriptions: ISubscription[] = [];
    mode: string = 'LOGIN'; // LOGIN | FORGOT_PASSWORD
    loading = { form: false };
    version = '';

    // ===== Second factor =====
    // Set when /login accepts the password but withholds the tokens. While this is present the
    // card swaps from the credentials form to the verification step.
    mfaChallenge: IMfaChallengeResponse;
    selectedMfaMethod: EMfaMethod;
    mfaCode = '';
    mfaQrSvg: SafeHtml;
    showTotpSecret = false;
    private challengeTimer: any;
    challengeSecondsLeft = 0;

    // Shown once, after the backend mints a first batch. The user cannot continue into the app
    // until they acknowledge it, because these codes are never recoverable afterwards.
    issuedRecoveryCodes: string[] = null;
    private pendingUser: IUser;

    // ===== First password =====
    // Set when the sign in answers that the person still has the first password of this server (a server made from an
    // image of API Maker : the ID of its instance). That password works once : the server refuses its tokens anything
    // but a password of the person's own, so the card asks for one before the panel opens. The tokens stay here : they
    // are used for that one request.
    firstPasswordUser: IUser = null;
    ownPassword = '';
    ownPasswordAgain = '';
    readonly OWN_PASSWORD_MIN = 8;
    readonly OWN_PASSWORD_MAX = 40; // what the sign in form takes

    constructor(
        private fb: FormBuilder,
        private userS: UserS,
        private generalS: GeneralCS,
        private ns: NotificationCS,
        private route: ActivatedRoute,
        private router: Router,
        private authCS: AuthCS<IUser>,
        private navigationS: NavigationS,
        public themeS: ThemeCS,
        private mfaS: MfaS,
        private sanitizer: DomSanitizer,
    ) {
        this.version = environment.VERSION;
        if (this.version.length > 13) this.version = '';
    }

    EThemeType = EThemeType;
    EMfaMethod = EMfaMethod;
    EMfaStage = EMfaStage;

    // What runs the code of custom APIs, shown on the branding panel; logos in assets/images/runtimes (devicon, MIT).
    runtimes = [
        { name: 'TypeScript', icon: 'typescript' },
        { name: 'Node.js', icon: 'nodejs' },
        { name: 'Bun', icon: 'bun' },
    ];

    toggleTheme() {
        this.themeS.setTheme(this.themeS.theme.value === EThemeType.DARK ? EThemeType.LIGHT : EThemeType.DARK);
    }

    /** Why the panel signed out by itself : its session was signed out somewhere else (`AuthCS.logout`). Said once. */
    signedOutNotice = '';

    ngOnInit() {
        this.createForm();
        try {
            this.signedOutNotice = sessionStorage.getItem(SIGNED_OUT_NOTICE) || '';
            sessionStorage.removeItem(SIGNED_OUT_NOTICE);
        } catch (e) {
            this.signedOutNotice = '';
        }
        this.subscriptions.push(this.route.data.subscribe((data: { mode: string }) => {
            this.mode = data.mode;
            this.generalS.setNewTitle(this.mode === 'FORGOT_PASSWORD' ? 'Forgot Password' : 'Login');
            this.loadCaptcha();
            if (this.mode === 'LOGIN') {
                this.form.get('password').setValidators([Validators.required, Validators.minLength(4), Validators.maxLength(40)]);
            }
        }));
    }

    latestCaptchaKey: string;
    /** The server asks for no captcha (a debug build, for local development) : the captcha is hidden. */
    captchaOff = false;

    async loadCaptcha() {
        try {
            const resp: any = await this.userS.getCaptcha();
            if (!resp) {
                this.ns.showError('Unable to load captcha. Please try again.');
                return;
            }
            this.captchaOff = resp.off === true;
            this.form.get('captcha').setValidators(this.captchaOff ? [] : [Validators.required]);
            this.form.get('captcha').updateValueAndValidity();
            if (this.captchaOff) return;
            // The BE wraps a PNG of see-through paper and dark ink in an <svg>. Its ink is drawn as a mask
            // the styles fill with a colour of the theme, so the captcha reads like the rest of the form.
            const picture = $('<div>').html(resp.data).find('svg image').attr('href');
            if (picture && /^data:image\/png;base64,[A-Za-z0-9+/=]+$/.test(picture)) {
                const ink = $('<span class="captcha-ink" role="img" aria-label="Captcha"></span>');
                ink[0].style.setProperty('--captcha-ink', `url("${picture}")`);
                $('#idSvg').empty().append(ink);
            } else {
                $('#idSvg').html(resp.data);
                setTimeout(() => {
                    $('#idSvg svg').attr('height', '50px').removeAttr('width');
                }, 100);
            }
            this.latestCaptchaKey = resp.key;
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to load captcha.');
        }
    }

    createForm() {
        this.form = this.fb.group(<IUser_P>{
            email: <any>['', [Validators.required, Validators.email]],
            password: <any>['', []],
            captcha: <any>['', [Validators.required]],
            captchaKey: <any>['', []],
        });
    }

    async save() {
        if (this.mode === 'LOGIN') await this.login();
        else if (this.mode === 'FORGOT_PASSWORD') await this.forgotPassword();
    }

    async login() {
        const formData: IUser = this.form.getRawValue();
        if (!this.captchaOff && !formData.captcha) return;

        if (this.form.invalid) return this.ns.showError('Please fill all required fields');
        try {
            this.loading.form = true;
            const user: IUser = <any>await this.userS.login(formData.email, formData.password, this.latestCaptchaKey, formData.captcha);
            if (user) {
                if (user.hasOwnProperty('message')) {
                    this.loading.form = false;
                    this.ns.showError('You have entered an invalid Captcha.');
                    return this.renewCaptcha();
                }

                // Password was right but a second factor is still owed — no tokens in this response.
                if (user.mfaChallenge) {
                    this.startMfaStep(user.mfaChallenge);
                    this.loading.form = false;
                    return;
                }

                await this.completeLogin(user);
            } else {
                this.ns.showError('Invalid Credentials.');
                // The server spends a captcha on every sign in it checks, whatever the password was : the next
                // try needs a new one.
                await this.renewCaptcha();
            }
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to login.');
            await this.renewCaptcha();
        }
    }

    /**
     * A new captcha in place of the one a sign in just used : what was typed for the old one is cleared.
     */
    private async renewCaptcha() {
        this.form.get('captcha').setValue('');
        await this.loadCaptcha();
    }

    /**
     * Shared tail of every successful sign in, whether or not a second factor was involved:
     * store the tokens, hydrate the user, load settings, go to the dashboard.
     */
    private async completeLogin(user: IUser) {
        if (user.mustChangePassword) return this.startFirstPasswordStep(user);
        this.ns.showSuccess('Login Success.');
        this.authCS.setAccessToken(user.accessToken);
        this.authCS.setRefreshToken(user.refreshToken);

        const gUser = await this.userS.getUserInfo(user._id);

        // Fill admin user for Developer user.
        if (gUser.userType === EUserType.DEVELOPER) gUser.user = <IUser_P>await this.userS.getUserInfo(<IUser_P>gUser.user);

        this.authCS.setUserToLocalStorage(gUser);
        await this.userS.loadSettings();

        this.navigationS.gotoDashboard();
    }

    // <editor-fold desc="First password">

    private startFirstPasswordStep(user: IUser) {
        this.firstPasswordUser = user;
        this.ownPassword = '';
        this.ownPasswordAgain = '';
        this.generalS.setNewTitle('Choose your password');
    }

    /** Why the password typed can not be saved yet ; '' when it can. */
    get ownPasswordProblem(): string {
        const password = this.ownPassword || '';
        if (password.length < this.OWN_PASSWORD_MIN) return `Your password needs ${this.OWN_PASSWORD_MIN} characters or more.`;
        if (password.length > this.OWN_PASSWORD_MAX) return `Your password can have ${this.OWN_PASSWORD_MAX} characters at most.`;
        if (password === this.form.get('password').value) return 'Choose another password than the one you signed in with.';
        if (password !== this.ownPasswordAgain) return 'The two passwords are not the same.';
        return '';
    }

    /**
     * Saves the person's own password with the token of the first one : the only request that token may make. The new
     * password ends the session of the first one, so the panel signs out, and the person signs in with its own.
     */
    async saveOwnPassword() {
        const problem = this.ownPasswordProblem;
        if (problem) return this.ns.showError(problem);
        const user = this.firstPasswordUser;
        try {
            this.loading.form = true;
            this.authCS.setAccessToken(user.accessToken);
            this.authCS.setRefreshToken(user.refreshToken);
            await this.userS.put<IUser>(user._id, { password: this.ownPassword }, { select: IModelBaseProps._id }).toPromise();
            this.loading.form = false;
            this.authCS.logout(OWN_PASSWORD_SAVED);
        } catch (e) {
            this.loading.form = false;
            this.authCS.setAccessToken('');
            this.authCS.setRefreshToken('');
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save your password.');
        }
    }

    /** Back to the credentials form : the session of the first password ends. */
    async cancelFirstPassword() {
        const user = this.firstPasswordUser;
        this.firstPasswordUser = null;
        this.ownPassword = '';
        this.ownPasswordAgain = '';
        this.generalS.setNewTitle('Login');
        this.form.get('password').setValue('');
        this.form.get('captcha').setValue('');
        await this.userS.signOut(user?.refreshToken);
        await this.loadCaptcha();
    }

    // </editor-fold>

    // <editor-fold desc="Second factor">

    private startMfaStep(challenge: IMfaChallengeResponse) {
        this.mfaChallenge = challenge;
        this.mfaCode = '';
        this.showTotpSecret = false;
        this.generalS.setNewTitle('Verify your sign in');

        // The QR markup is generated by our own backend, never by user input, so bypassing the
        // sanitizer here is safe — and necessary, because Angular strips <svg><path> otherwise.
        this.mfaQrSvg = challenge.totpQrSvg ? this.sanitizer.bypassSecurityTrustHtml(challenge.totpQrSvg) : null;

        // Prefer the authenticator when the user has one: it works offline and instantly.
        this.selectedMfaMethod = challenge.availableMethods.includes(EMfaMethod.TOTP)
            ? EMfaMethod.TOTP
            : challenge.availableMethods[0];

        this.startChallengeCountdown(challenge.expiresInSeconds);
    }

    selectMfaMethod(method: EMfaMethod) {
        if (this.selectedMfaMethod === method) return;
        this.selectedMfaMethod = method;
        this.mfaCode = '';
    }

    get mfaCodePlaceholder(): string {
        if (this.selectedMfaMethod === EMfaMethod.RECOVERY_CODE) return 'XXXX-XXXX-XXXX';
        return '6 digit code';
    }

    get mfaCodeMaxLength(): number {
        return this.selectedMfaMethod === EMfaMethod.RECOVERY_CODE ? 20 : 10;
    }

    async verifyMfa() {
        if (!this.mfaCode?.trim()) return this.ns.showError('Please enter your verification code.');
        try {
            this.loading.form = true;
            const user: IUser = <any>await this.mfaS.verify(this.mfaChallenge.mfaToken, this.selectedMfaMethod, this.mfaCode.trim());
            this.stopTimers();

            // A first batch of recovery codes was just minted. They exist nowhere else, so hold
            // the user on this screen until they confirm they have saved them.
            if (user?.recoveryCodes?.length) {
                this.issuedRecoveryCodes = user.recoveryCodes;
                this.pendingUser = user;
                this.mfaChallenge = null;
                this.loading.form = false;
                return;
            }

            this.mfaChallenge = null;
            await this.completeLogin(user);
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.mfaCode = '';
            this.ns.showErrorFromResponse(e.error || e, 'Unable to verify the code.');
            // A dead challenge (expired, or too many wrong codes) cannot be retried — send the
            // user back to the credentials form with a fresh captcha rather than leaving them
            // typing into an input that can no longer succeed.
            if (this.isChallengeDeadError(e)) this.cancelMfa();
        }
    }

    /**
     * Back to the credentials form. The challenge is left to expire on the server on its own.
     */
    cancelMfa() {
        this.stopTimers();
        this.mfaChallenge = null;
        this.mfaCode = '';
        this.mfaQrSvg = null;
        this.generalS.setNewTitle('Login');
        this.form.get('password').setValue('');
        this.form.get('captcha').setValue('');
        this.loadCaptcha();
    }

    async acknowledgeRecoveryCodes() {
        const user = this.pendingUser;
        this.issuedRecoveryCodes = null;
        this.pendingUser = null;
        this.loading.form = true;
        try {
            await this.completeLogin(user);
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to complete sign in.');
        }
        this.loading.form = false;
    }

    async copyRecoveryCodes() {
        await navigator.clipboard.writeText(this.issuedRecoveryCodes.join('\n'));
        this.ns.showSuccess('Recovery codes copied to clipboard.');
    }

    downloadRecoveryCodes() {
        const content = [
            'Recovery codes',
            `Account: ${this.form.get('email').value}`,
            `Generated: ${new Date().toISOString()}`,
            '',
            'Each code works once. Keep them somewhere you can reach without this account.',
            '',
            ...this.issuedRecoveryCodes,
        ].join('\n');

        const url = URL.createObjectURL(new Blob([content], { type: 'text/plain' }));
        const link = document.createElement('a');
        link.href = url;
        link.download = 'recovery-codes.txt';
        link.click();
        URL.revokeObjectURL(url);
    }

    private isChallengeDeadError(e: any): boolean {
        const message: string = e?.error?.errors?.[0]?.message || e?.errors?.[0]?.message || '';
        return message.includes('expired') || message.includes('sign in again') || message.includes('no longer available');
    }

    private startChallengeCountdown(seconds: number) {
        clearInterval(this.challengeTimer);
        this.challengeSecondsLeft = seconds || 0;
        this.challengeTimer = setInterval(() => {
            this.challengeSecondsLeft--;
            if (this.challengeSecondsLeft > 0) return;
            clearInterval(this.challengeTimer);
            if (this.mfaChallenge) {
                this.ns.showError('Your verification session expired. Please sign in again.');
                this.cancelMfa();
            }
        }, 1000);
    }

    get challengeTimeLeftLabel(): string {
        const minutes = Math.floor(Math.max(0, this.challengeSecondsLeft) / 60);
        const seconds = Math.max(0, this.challengeSecondsLeft) % 60;
        return `${minutes}:${seconds.toString().padStart(2, '0')}`;
    }

    private stopTimers() {
        clearInterval(this.challengeTimer);
    }

    async copyTotpSecret() {
        await navigator.clipboard.writeText((this.mfaChallenge.totpSecret || '').replace(/\s/g, ''));
        this.ns.showSuccess('Secret copied to clipboard.');
    }

    // </editor-fold>

    async forgotPassword() {
        console.log('Forgot Password.');
    }

    ngOnDestroy() {
        this.stopTimers();
        this.generalS.unsubscribe(this.subscriptions);
    }
}
