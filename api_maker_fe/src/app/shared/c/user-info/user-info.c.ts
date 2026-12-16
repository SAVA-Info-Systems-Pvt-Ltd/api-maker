import { Component, ElementRef, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { EFormAction } from 'common/app/enums/EFormAction';
import { IEventData } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ISubscription } from 'rxjs-compat/Subscription';
import { IUser, IUser_P } from 'src/app/interfaces/shared/models/IUser';
import { UserS } from 'src/app/services/models/user.s';
import { AuthCS } from '../../../../../common/app/services/auth-c.s';
import { EventCenterCS } from '../../../../../common/app/services/event-center-c.s';
import { IModelBaseProps } from '../../../../assets/schema-types/InterfaceProps';
import { EApiPaths } from '../../../../assets/schema-types/types';
import { EUserType } from '../../../enums/shared/EUserType';

/** What is shown of a Git URL : where it points, never its credentials. */
interface IGitUrlInfo {
    host: string; // "github.com"
    path: string; // "acme/shop-api"
    webUrl: string; // the repository in the browser
    faIcon: string;
    /** User name of the URL. Only when a password comes with it : alone, that part is often the access token itself. */
    user: string;
    hasCredentials: boolean;
}

/** The values the dialog opened with : what differs from them is what an update changes. */
interface ISavedValues {
    name: string;
    email: string;
    apiPath: string;
    gitUrlWithCredentials: string;
    gitCommitUserEmail: string;
}

@Component({
    selector: 'app-user-info',
    templateUrl: './user-info.c.html',
    styleUrls: ['./user-info.c.scss'],
})
export class UserInfoC implements OnInit, OnDestroy {
    /** The sign in form accepts a password of 4 to 40 characters : anything else would lock the user out. */
    readonly PASSWORD_MIN = 4;
    readonly PASSWORD_MAX = 40;
    readonly API_PATH_MIN = 3;

    loading = {
        form: false, // saving : the loader covers the whole dialog
        data: false, // reading the account : the loader covers the body only, the dialog can still be closed
    };

    form: FormGroup;
    subscriptions: ISubscription[] = [];
    dataOriginal: IUser;
    loadFailed = false;

    showPassField: boolean = false;
    showPassword: boolean = false;
    showGitUrl: boolean = false;

    /** What the headline, the hints and the footer show : worked out once per change, not once per change detection. */
    view = {
        name: '',
        email: '',
        apiPath: '',
        initials: '?',
        roleLabel: 'Admin',
        commitEmail: '',
        gitUrl: '',
        git: <IGitUrlInfo>null,
        apiPathChanged: false,
        changes: <string[]>[],
        invalid: <string[]>[],
    };

    /** Section the dialog was opened for ('git' from the Git page) : it is shown with a ring for a moment. */
    focus: string;
    /** Key of the value which was just copied : its button shows a tick for a moment instead of a second toast. */
    copied: string;
    apiPathMax = 25;
    readonly apiUrlStart = `${EApiPaths.API}${EApiPaths.GEN}/`;

    @ViewChild('passwordInput') passwordInput: ElementRef<HTMLInputElement>;
    @ViewChild('gitUrlInput') gitUrlInput: ElementRef<HTMLTextAreaElement>;

    private saved: ISavedValues;
    private loadCount = 0;
    private copiedTimer: any;
    private focusTimer: any;

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private userS: UserS,
        private generalS: GeneralCS,
        private authCS: AuthCS<IUser>,
        public eventCenterCS: EventCenterCS,
    ) {
    }

    ngOnInit(): void {
        this.createForm();
        this.subscriptions.push(this.form.valueChanges.subscribe(() => this.refreshView()));
        this.subscriptions.push(this.eventCenterCS.userInfo.subscribe(async (data: IEventData) => {
            if (!data) return;
            this.dataOriginal = data.data;
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE) {
                // The dialog opens at once, with the loader on it : the click is answered while the account is read.
                this.showModal(data.focus);
                await this.fillUserDataInForm();
            }
        }));
    }

    createForm() {
        this.form = this.fb.group(<IUser_P>{
            name: <any>[null, [Validators.required, Validators.minLength(3)]],
            email: <any>[null, [Validators.required, Validators.email]],
            // duplicate with dev-user-form
            apiPath: <any>[null, this.apiPathValidators()],
            // Empty keeps the current password, so it is not required.
            password: <any>[null, [Validators.minLength(this.PASSWORD_MIN), Validators.maxLength(this.PASSWORD_MAX)]],
            gitUrlWithCredentials: <any>[null, []],
            gitCommitUserEmail: <any>[null, []],
        });
    }

    /** The path of a developer account can be longer than the one of an admin, see dev-user-form. */
    private apiPathValidators() {
        this.apiPathMax = this.authCS.gUser?.userType === EUserType.DEVELOPER ? 45 : 25;
        return [Validators.required, Validators.minLength(this.API_PATH_MIN), Validators.maxLength(this.apiPathMax), Validators.pattern('[a-zA-Z0-9_-]*$')];
    }

    get canSave(): boolean {
        return !this.loading.form && !this.loading.data && !this.loadFailed && this.form.valid && this.view.changes.length > 0;
    }

    /** A new password signs the user out after the update. */
    get willSignOut(): boolean {
        return !!this.form.get('password').value;
    }

    async save() {
        // No "sava-no-dbl-click" on the button : it enables the button again after a second, whatever [disabled] says.
        if (!this.canSave) return;

        const formData: IUser = this.form.getRawValue();
        formData._id = this.authCS.gUser._id;
        formData.userType = this.authCS.gUser.userType;
        if (!this.validateDataAndShowError(formData)) return;

        try {
            this.loading.form = true;
            const pass = this.form.get('password').value;
            if (formData._id) {
                if (pass) formData.password = pass;
                else delete formData.password;

                if (formData.gitUrlWithCredentials) {
                    // A pasted URL often ends with a space or a line break : Git would take it as part of the address.
                    formData.gitUrlWithCredentials = this.clean(formData.gitUrlWithCredentials);
                }
            }
            const res = await this.userS.put<IUser>(formData._id, formData, { select: IModelBaseProps._id }).toPromise();
            if (res) {
                this.ns.showSuccess('User info updated successfully.');
                this.hideModal();
                if (!pass) this.eventCenterCS.gUser.next({ action: EFormAction.REFRESH_G_USER });
                if (pass) {
                    setTimeout(() => {
                        this.authCS.logout();
                    }, 300);
                }
            }
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save user.');
        }
    }

    validateDataAndShowError(formData: IUser): boolean {
        if (!formData.apiPath) {
            this.ns.showError('Please provide apiPath');
            return false;
        }
        return true;
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
        clearTimeout(this.copiedTimer);
        clearTimeout(this.focusTimer);
    }

    showModal(focus?: string) {
        this.showPassField = false;
        this.showPassword = false;
        this.showGitUrl = false;
        this.loadFailed = false;
        this.saved = undefined;
        this.focus = focus;

        // Until the account is read, the headline shows who is signed in instead of an empty card.
        this.form.reset();
        const gUser = this.authCS.gUser;
        this.form.patchValue({
            name: gUser?.name,
            email: gUser?.email,
            apiPath: gUser?.apiPath,
        });

        $('#idUserInfoForm').modal('show');
        // The Git URL of the form is readable text : it does not stay behind once the dialog is closed.
        $('#idUserInfoForm').off('hidden.bs.modal.userInfo').one('hidden.bs.modal.userInfo', () => {
            this.loadCount++; // an answer which is still on its way is not filled in
            this.loading.data = false;
            this.saved = undefined;
            this.form.reset();
        });
    }

    hideModal() {
        $('#idUserInfoForm').modal('hide');
    }

    async fillUserDataInForm() {
        const loadNo = ++this.loadCount;
        try {
            this.loading.data = true;
            this.loadFailed = false;
            const data: IUser = (await this.userS.getById<IUser>(this.authCS.gUser._id).toPromise()).data;
            if (loadNo !== this.loadCount) return; // the dialog was opened again meanwhile
            this.form.get('apiPath').setValidators(this.apiPathValidators());
            this.form.reset();
            this.form.patchValue(data);
            // What the account already holds and the form refuses is said at once : it is why the update is not possible.
            Object.values(this.form.controls).forEach(control => control.invalid && control.markAsTouched());
            this.loading.data = false;

            // A repository which is not set yet is typed in straight away.
            this.showGitUrl = !this.clean(this.form.get('gitUrlWithCredentials').value);
            this.saved = this.currentValues();
            this.refreshView();
            this.bringForward();
        } catch (e) {
            if (loadNo !== this.loadCount) return;
            console.log(e);
            this.loading.data = false;
            this.loadFailed = true;
        }
    }

    /** True when a control is invalid and the user has interacted with it, or it came invalid from the account. */
    invalid(controlName: string): boolean {
        const c = this.form.get(controlName);
        return !!c && c.invalid && (c.touched || c.dirty);
    }

    get nameError(): string {
        return this.form.get('name').errors?.required ? 'Name is required.' : 'Name must be at least 3 characters.';
    }

    get emailError(): string {
        return this.form.get('email').errors?.required ? 'Email is required.' : 'Please provide a valid email address.';
    }

    get apiPathError(): string {
        const errors = this.form.get('apiPath').errors || {};
        if (errors.required) return 'API path is required.';
        if (errors.pattern) return 'Only letters, digits, underscore and hyphen (a-z, 0-9, _, -).';
        return `API path must be ${this.API_PATH_MIN}–${this.apiPathMax} characters.`;
    }

    // <editor-fold desc="Password">

    changePassword() {
        this.showPassField = true;
        this.showPassword = false;
        setTimeout(() => this.passwordInput?.nativeElement.focus());
    }

    keepPassword() {
        this.showPassField = false;
        this.showPassword = false;
        this.form.get('password').reset();
    }

    // </editor-fold>

    /**
     * The path is written in lower case as it is typed, so what is read is what is saved : the field used to show
     * lower case letters through CSS only. A path which the account already holds is left as it is.
     */
    lowerCaseApiPath(input: HTMLInputElement) {
        const lower = input.value.toLowerCase();
        if (lower === input.value) return;
        const caret = input.selectionStart;
        this.form.get('apiPath').setValue(lower);
        input.setSelectionRange(caret, caret);
    }

    // <editor-fold desc="Git">

    editGitUrl() {
        this.showGitUrl = true;
        setTimeout(() => this.gitUrlInput?.nativeElement.focus());
    }

    /** A Git URL is one line : a line break typed or pasted into it would become part of the address. */
    oneLineGitUrl(input: HTMLTextAreaElement) {
        const oneLine = input.value.replace(/[\r\n]+/g, '');
        if (oneLine !== input.value) this.form.get('gitUrlWithCredentials').setValue(oneLine);
    }

    /** Where a Git URL points, or null when it can not be read as an http(s) address. Its credentials never leave this function. */
    private describeGitUrl(plainGitUrl: string): IGitUrlInfo {
        if (!plainGitUrl) return null;
        try {
            const url = new URL(plainGitUrl);
            if (url.protocol !== 'http:' && url.protocol !== 'https:') return null;

            const path = decodeURIComponent(url.pathname).replace(/^\/+/, '').replace(/\/+$/, '').replace(/\.git$/i, '');
            if (!url.host || !path) return null;
            return {
                host: url.host,
                path,
                webUrl: `${url.protocol}//${url.host}/${path.split('/').map(encodeURIComponent).join('/')}`,
                faIcon: this.gitHostIcon(url.hostname.toLowerCase()),
                user: url.password ? decodeURIComponent(url.username) : '',
                hasCredentials: !!(url.username || url.password),
            };
        } catch (e) {
            return null;
        }
    }

    private gitHostIcon(hostname: string): string {
        if (hostname === 'dev.azure.com' || hostname.endsWith('.visualstudio.com')) return 'fab fa-microsoft';
        if (hostname === 'bitbucket.org') return 'fab fa-bitbucket';
        // Self-managed installations keep the name of the product : "github.acme.com", "gitlab.acme.com".
        if (hostname.includes('github')) return 'fab fa-github';
        if (hostname.includes('gitlab')) return 'fab fa-gitlab';
        return 'fab fa-git-alt';
    }

    // </editor-fold>

    async copy(value: string, key: string) {
        if (!value) return;
        try {
            await navigator.clipboard.writeText(value);
            this.copied = key;
            clearTimeout(this.copiedTimer);
            this.copiedTimer = setTimeout(() => (this.copied = undefined), 1600);
        } catch {
            this.ns.showError('Unable to copy to clipboard.');
        }
    }

    private clean(value: any): string {
        return (value ?? '').toString().trim();
    }

    private currentValues(): ISavedValues {
        const value = this.form.getRawValue();
        return {
            name: this.clean(value.name),
            email: this.clean(value.email),
            apiPath: this.clean(value.apiPath),
            gitUrlWithCredentials: this.clean(value.gitUrlWithCredentials),
            gitCommitUserEmail: this.clean(value.gitCommitUserEmail),
        };
    }

    /** Works out what the headline, the hints and the footer show from the form. */
    private refreshView() {
        const now = this.currentValues();
        const saved = this.saved;

        const changes: string[] = [];
        if (saved) {
            if (now.name !== saved.name) changes.push('Name');
            if (now.email !== saved.email) changes.push('E-Mail Address');
            if (this.willSignOut) changes.push('Password');
            if (now.apiPath !== saved.apiPath) changes.push('API Path');
            if (now.gitUrlWithCredentials !== saved.gitUrlWithCredentials) changes.push('Git URL');
            if (now.gitCommitUserEmail !== saved.gitCommitUserEmail) changes.push('Git commit user email');
        }

        const labels: { [controlName: string]: string } = {
            name: 'Name',
            email: 'E-Mail Address',
            password: 'Password',
            apiPath: 'API Path',
        };
        const words = now.name.split(/\s+/).filter(Boolean);
        const userType = this.authCS.gUser?.userType;

        this.view = {
            name: now.name,
            email: now.email,
            apiPath: now.apiPath,
            initials: words.slice(0, 2).map(w => w[0]).join('').toUpperCase() || '?',
            roleLabel: userType === EUserType.ROOT ? 'Root' : userType === EUserType.DEVELOPER ? 'Developer' : 'Admin',
            // The author Git writes on a commit : the name of the account, with its email when no other one is given.
            commitEmail: now.gitCommitUserEmail || now.email,
            gitUrl: now.gitUrlWithCredentials,
            git: this.describeGitUrl(now.gitUrlWithCredentials),
            apiPathChanged: !!saved && now.apiPath !== saved.apiPath,
            changes,
            invalid: Object.keys(labels).filter(name => this.form.get(name).invalid).map(name => labels[name]),
        };
    }

    /** Opened for one section (the Git page asks for 'git') : it gets a ring for a moment, and the cursor when it is empty. */
    private bringForward() {
        clearTimeout(this.focusTimer);
        if (!this.focus) return;
        if (this.focus === 'git' && this.showGitUrl) setTimeout(() => this.gitUrlInput?.nativeElement.focus());
        this.focusTimer = setTimeout(() => (this.focus = undefined), 2600);
    }
}
