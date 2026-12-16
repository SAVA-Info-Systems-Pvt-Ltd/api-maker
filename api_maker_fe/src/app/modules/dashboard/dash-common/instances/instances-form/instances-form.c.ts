import { Component, ElementRef, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EInstanceType } from 'src/app/enums/shared/EInstanceType';
import { IBaseDropdown } from 'src/app/interfaces/shared/IBaseDropdown';
import { IInstance, IInstance_P } from 'src/app/interfaces/shared/models/IInstance';
import { DataProviderS } from 'src/app/services/data-provider.s';
import { InstanceS } from 'src/app/services/models/instance.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EApiPaths, IAPIResponse, IQueryFormat } from 'src/assets/schema-types/types';
import { environment } from 'src/environments/environment';
import { AuthCS } from '../../../../../../../common/app/services/auth-c.s';
import { IInstanceProps, IModelBaseProps } from '../../../../../../assets/schema-types/InterfaceProps';
import { IUser } from '../../../../../interfaces/shared/models/IUser';
import { EventCenterS } from '../../../../../services/utils/event-center.s';
import { ISecret, ISecret_P } from '../../../../../interfaces/shared/models/ISecret';
import { SecretS } from '../../../../../services/models/secret.s';
import { EGitSyncType } from 'src/app/enums/shared/git/EGitSyncType';
import { EUserType } from 'src/app/enums/shared/EUserType';
import { IDbJob } from 'src/app/interfaces/shared/models/IDbInstaller';
import { engineLogo, engineOfInstanceType } from 'src/app/services/models/db-installer.s';
import { DbInstallDialogC } from 'src/app/shared/c/db-install-dialog/db-install-dialog.c';

/** How the form shows one database type : its tile, its logo, and what its connection string looks like. */
interface IInstanceTypeView {
    value: EInstanceType;
    name: string; // as the list of types names it : "MySQL | TiDB | Percona XtraDB"
    short: string; // on the tile : "MySQL"
    also?: string; // the databases which connect the same way : "TiDB · Percona XtraDB"
    icon: string;
    example?: string; // what the value of the key looks like in the secret
    docs?: string; // the page of the docs about its connection strings
    words?: RegExp; // how a key of the secret names this database
}

type TInstanceTest = 'idle' | 'testing' | 'ok' | 'failed';
type TSecretKeyPart = 'connection' | 'username' | 'password';

const svg = './assets/images/svg';
const connectionStringDocs = `${environment.DOCS_HOST_PORT}/docs/Database-connection-string`;

/** The examples are the ones of the default secret every account starts with, without their options. */
const typeViews: { [type: string]: Partial<IInstanceTypeView> } = {
    [EInstanceType.MONGO_DB]: {
        short: 'MongoDB',
        icon: `${svg}/MONGO_DB.svg`,
        example: 'mongodb://username:password@host:27017',
        docs: `${connectionStringDocs}/mongodb-connection-strings.html`,
        words: /mongo/i,
    },
    [EInstanceType.MYSQL_DB]: {
        short: 'MySQL',
        also: 'TiDB · Percona XtraDB',
        icon: `${svg}/MYSQL_DB.svg`,
        example: 'mysql://username:password@host:3306',
        docs: `${connectionStringDocs}/mysql-connection-strings.html`,
        words: /mysql|tidb|percona|xtradb/i,
    },
    [EInstanceType.MARIA_DB]: {
        short: 'MariaDB',
        icon: `${svg}/MARIA_DB.svg`,
        example: 'mariadb://username:password@host:3306',
        docs: `${connectionStringDocs}/mariadb-connection-strings.html`,
        words: /maria/i,
    },
    [EInstanceType.POSTGRE_SQL_DB]: {
        short: 'PostgreSQL',
        icon: `${svg}/POSTGRE_SQL_DB.svg`,
        example: 'postgresql://username:password@host:5432',
        docs: `${connectionStringDocs}/postgres-connection-strings.html`,
        words: /postgre|(^|[ _.-])pg($|[ _.-])/i,
    },
};

/** The backend refuses a pool smaller than this (MongooseInstances_Vali). */
const minPoolConnections = 10;

/** The databases the Database Installer installs in one click, in the order of the form. */
const quickEngines = [
    { id: 'postgresql', name: 'PostgreSQL', logo: engineLogo('postgresql') },
    { id: 'mysql', name: 'MySQL', logo: engineLogo('mysql') },
    { id: 'mongodb', name: 'MongoDB', logo: engineLogo('mongodb') },
    { id: 'mariadb', name: 'MariaDB', logo: engineLogo('mariadb') },
];

@Component({
    selector: 'app-w-instances-form',
    templateUrl: './instances-form.c.html',
    styleUrls: ['./instances-form.c.scss'],
})
export class InstancesFormC implements OnInit, OnDestroy {
    EGitSyncType = EGitSyncType;
    @Input() data: IFormDataInstance<IInstance>;
    @ViewChild('body') body: ElementRef<HTMLElement>;
    @ViewChild('nameInput') nameInput: ElementRef<HTMLInputElement>;
    @ViewChild('dbInstall') dbInstall: DbInstallDialogC;

    // form : test or save is running. data : the form is being read.
    loading = {
        form: false,
        data: false,
    };

    loadFailed = false;
    EFormMode = EFormMode;
    EInstanceType = EInstanceType;
    IInstanceProps = IInstanceProps;

    form: FormGroup;
    subscriptions: ISubscription[] = [];
    instanceTypes: IBaseDropdown[] = [];
    types: IInstanceTypeView[] = [];
    connectionStringSecrets: IBaseDropdown[] = [];
    instanceTested;
    isFromMarkTested;

    // The last test : its answer stays in the dialog until the form changes.
    test: { state: TInstanceTest; message?: string; took?: string; forSave?: boolean } = { state: 'idle' };
    // What the template reads, worked out once per change of the form.
    view = {
        type: <IInstanceTypeView>undefined,
        name: '',
        isMongo: false,
        isRenamed: false,
        missing: <{ [prop: string]: string }>{}, // per field, the saved key which the secret does not have any more
        todo: <string[]>[], // what keeps the form from being saved
        todoLabel: '', // "To fill" while those are only empty, "To fix" once one of them holds a wrong value
    };

    readonly minPoolConnections = minPoolConnections;
    readonly quickEngines = quickEngines;
    /** The account has no instance yet : the form offers a database made in one click first. */
    noInstanceYet = false;
    readonly apiUrlStart = `${EApiPaths.API}${EApiPaths.GEN}/`;
    readonly namePlaceholder = '<instance>';
    apiPath = '';

    // In Add mode the keys are picked for the user : never over a key they chose themselves.
    private picked: { [prop: string]: boolean } = {};
    private areKeysLoaded = false;
    private saved: IInstance; // the instance as it was read, to edit or view
    private openAction: EFormAction;
    private openCount = 0;

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private instanceS: InstanceS,
        public generalS: GeneralCS,
        private authCS: AuthCS<IUser>,
        private dataProviderS: DataProviderS,
        private eventCenterS: EventCenterS,
        private secretS: SecretS,
        public constantsS: ConstantsS,
    ) {
    }

    async ngOnInit() {
        this.instanceTypes = this.dataProviderS.getInstanceTypes();
        this.types = this.instanceTypes.map(type => this.getTypeView(<EInstanceType>type.value, type.name));
        this.createForm();
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            // The channel also carries SAVED / UPDATED, which this form sends to its page.
            if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE || data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE || data.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                await this.open(data.action);
            }
        }));

        // subscribe for secret related changes
        this.subscriptions.push(this.eventCenterS.headerC.dataSecretForm.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            if (data.action === EFormAction.UPDATED) {
                this.eventCenterS.headerC.secManFormC.hideModal();
                await this.loadConnectionStringFromSecret();
                this.dropMissingKeys();
                this.suggestKeys();
                this.refreshView();
            }
        }));
    }

    showModal() {
        $('#idInstancesForm').modal('show');
    }

    hideModal() {
        $('#idInstancesForm').modal('hide');
    }

    /**
     * Reads what the form needs, under a loader : the keys of the secret and, to edit or view, the instance.
     * Nothing of the instance opened before shows meanwhile.
     */
    private async open(action: EFormAction) {
        const openCount = ++this.openCount;
        this.openAction = action;
        this.loadFailed = false;
        this.loading.form = false;
        this.loading.data = true;
        this.picked = {};
        this.saved = undefined;
        this.apiPath = this.authCS.getUserPath() || '';
        this.form.enable();
        this.form.reset();
        this.resetTest();
        this.refreshView();

        this.noInstanceYet = false;
        try {
            const [, res] = await Promise.all([
                this.loadConnectionStringFromSecret(),
                action === EFormAction.OPEN_FORM_IN_ADD_MODE ? undefined : this.instanceS.getById<IInstance>(this.data.formData._id).toPromise(),
                action === EFormAction.OPEN_FORM_IN_ADD_MODE ? this.readFirstInstance() : undefined,
            ]);
            if (openCount !== this.openCount) return; // opened again meanwhile : that open fills the form.

            if (action === EFormAction.OPEN_FORM_IN_ADD_MODE) this.setDefaultValuesInForm();
            else {
                this.form.patchValue(res.data);
                this.saved = res.data;
                this.dropMissingKeys();
                // this.form.get('name').disable();
                // Without an event : the listeners of manageValidations would work the status of the group out again
                // while its controls are disabled one by one, and leave it enabled.
                if (action === EFormAction.OPEN_FORM_IN_VIEW_MODE) this.form.disable({ emitEvent: false });
            }
        } catch (e) {
            if (openCount !== this.openCount) return;
            this.loadFailed = true;
        }

        this.form.markAsPristine();
        this.form.markAsUntouched();
        this.resetTest();
        this.loading.data = false;
        this.refreshView();
        if (action === EFormAction.OPEN_FORM_IN_ADD_MODE && !this.loadFailed) setTimeout(() => this.nameInput?.nativeElement.focus());
    }

    retryOpen() {
        return this.open(this.openAction);
    }

    // <editor-fold desc="A new database, in one click">

    /** Admins install databases : the Database Installer belongs to them and to the root user. */
    get canInstallDatabase(): boolean {
        return this.authCS.gUser?.userType === EUserType.ADMIN;
    }

    /** The engine of the type chosen, when the installer installs it : what "New database" opens on. */
    get installableEngine(): string | undefined {
        return engineOfInstanceType(this.view.type?.value);
    }

    /** Whether the account has an instance yet : until it has one, the form offers a database made in one click. */
    private async readFirstInstance() {
        try {
            const query: IQueryFormat = { find: { user: <any>this.authCS.getUserId() }, limit: 1 };
            const found = await this.instanceS.query<IInstance[]>(query).toPromise();
            this.noInstanceYet = !(found?.data || []).length;
        } catch (e) {
            this.noInstanceYet = false;
        }
    }

    /** Opens "Create a database and its instance", on the engine given, else on the type chosen. */
    createDatabase(engine?: string) {
        this.dbInstall.open(engine || this.installableEngine);
    }

    /** A database was installed : with its instance, the form is done ; without one, its key can be picked now. */
    async onDatabaseInstalled(job: IDbJob) {
        if (job?.instance) {
            this.ns.showSuccess(`The database ${job.name} and its instance ${job.instance} are ready.`);
            this.data.eventChannel.emit({ action: EFormAction.SAVED });
            return;
        }
        await this.loadConnectionStringFromSecret();
        this.refreshView();
    }

    // </editor-fold>

    createForm() {
        this.form = this.fb.group(<IInstance_P>{
            type: <any>[null, [Validators.required]],
            // The characters the backend accepts in a name (ajv/base/name).
            name: <any>[null, [Validators.required, Validators.pattern(/^[a-zA-Z0-9_ \-]+$/)]],
            // label: <any>[null, [Validators.required]],
            connectionString: <any>[null, [Validators.required]],
            connectionStringSandbox: <any>[null, []],
            maxPoolConnections: <any>[null, [Validators.required, Validators.min(minPoolConnections)]],
        });
        this.manageValidations();
    }

    manageValidations() {
        this.form.valueChanges.subscribe(() => {
            this.resetTest();
            this.refreshView();
        });

        const type = this.form.get(IInstanceProps.type);
        const maxPoolConnections = this.form.get(IInstanceProps.maxPoolConnections);
        // eslint-disable-next-line @typescript-eslint/no-shadow
        type.valueChanges.subscribe(async (type: EInstanceType) => {
            if (!type) return;
            // MongoDB has no such field in the form : its value is set on save.
            if (type === EInstanceType.MONGO_DB) maxPoolConnections.setValidators([]);
            else maxPoolConnections.setValidators([Validators.required, Validators.min(minPoolConnections)]);

            maxPoolConnections.updateValueAndValidity();
        });
    }

    setDefaultValuesInForm() {
        this.loading.form = false;
        this.form.get(IInstanceProps.maxPoolConnections).setValue(10000);
        this.form.get(IInstanceProps.type).setValue(this.instanceTypes[0].value);
        this.suggestKeys();
    }

    // <editor-fold desc="Database type">

    private getTypeView(value: EInstanceType, name: string): IInstanceTypeView {
        return {
            value,
            name,
            short: name,
            icon: `${svg}/${value}.svg`,
            ...typeViews[value],
        };
    }

    setType(type: EInstanceType) {
        const control = this.form.get(IInstanceProps.type);
        if (control.disabled || control.value === type) return;
        control.setValue(type);
        control.markAsDirty();
        this.suggestKeys();
    }

    /** The tiles are one radio group : the arrows move the choice, Tab leaves the group. */
    onTypeKey(event: KeyboardEvent, index: number) {
        const step = (event.key === 'ArrowRight' || event.key === 'ArrowDown') ? 1 : (event.key === 'ArrowLeft' || event.key === 'ArrowUp') ? -1 : 0;
        if (!step || this.form.disabled) return;
        event.preventDefault();
        const next = (index + step + this.types.length) % this.types.length;
        this.setType(this.types[next].value);
        const tiles = (<HTMLElement>event.currentTarget).parentElement.querySelectorAll<HTMLElement>('.ins-type');
        tiles[next]?.focus();
    }

    // </editor-fold>

    // <editor-fold desc="Keys of the secret">

    /** A key was chosen by hand : no suggestion replaces it. */
    keyPicked(prop: string) {
        this.picked[prop] = true;
    }

    /**
     * In Add mode, the keys of the secret which name the chosen database are picked for the user, like
     * "common.connectionString.postgresql" for PostgreSQL. No such key : the field stays empty, to be chosen.
     */
    private suggestKeys() {
        if (this.data.mode !== EFormMode.ADD || this.loadFailed) return;
        const type: EInstanceType = this.form.get(IInstanceProps.type).value;
        const suggest = (prop: string, key: string) => {
            const control = this.form.get(prop);
            if (!this.picked[prop] && control.value !== (key || null)) control.setValue(key || null);
        };

        suggest(IInstanceProps.connectionString, this.findKey(type, 'connection'));
    }

    /**
     * A dropdown empties a value which is not among its options, and does so in the middle of change detection.
     * The form does it first, so nothing changes under the template : the key the instance was saved with is named
     * next to its field instead (view.missing).
     */
    private dropMissingKeys() {
        const drop = (prop: string, keys: IBaseDropdown[]) => {
            const control = this.form.get(prop);
            if (control.value && !_.find(keys, { value: control.value })) control.setValue(null);
        };
        drop(IInstanceProps.connectionString, this.connectionStringSecrets);
        drop(IInstanceProps.connectionStringSandbox, this.connectionStringSecrets);
    }

    private findKey(type: EInstanceType, part: TSecretKeyPart): string {
        const words = typeViews[type]?.words;
        if (!words) return;
        const partOf = (key: string): TSecretKeyPart => {
            const last = key.split('.').pop();
            return /user/i.test(last) ? 'username' : /pass|pwd/i.test(last) ? 'password' : 'connection';
        };
        const keys = this.connectionStringSecrets.map(secret => secret.value).filter(key => words.test(key) && partOf(key) === part);
        // The string of the sandbox is another field ; a key which says "connection" before one which does not ; the shortest.
        return _.sortBy(keys, [key => /sandbox/i.test(key), key => !/connection|conn|ur[il]/i.test(key), 'length'])[0];
    }

    async loadConnectionStringFromSecret() {
        try {
            const secrets = await this.instanceS.getConnectionStringSecret().toPromise();
            this.connectionStringSecrets = <any>secrets?.data || [];
            this.areKeysLoaded = true;
        } catch (e) {
            this.areKeysLoaded = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to load connection string.');
        }
    }

    async openSecret() {
        this.eventCenterS.headerC.dataSecretForm.formData = await this.getDefaultSecret();
        this.eventCenterS.headerC.dataSecretForm.mode = EFormMode.EDIT;
        this.eventCenterS.headerC.dataSecretForm.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.eventCenterS.headerC.secManFormC.showModal();
    }

    private async getDefaultSecret(): Promise<ISecret> {
        const query: IQueryFormat = {
            find: <ISecret_P>{
                user: <any>this.authCS.getUserId(),
                active: true,
                isDefault: true,
            },
        };
        return (await this.secretS.query<ISecret[]>(query).toPromise()).data?.[0];
    }

    // </editor-fold>

    // <editor-fold desc="What the template reads">

    private refreshView() {
        const value: IInstance = this.form.getRawValue();
        const type = value.type;
        const view = this.view;
        view.type = type ? (_.find(this.types, { value: type }) || this.getTypeView(type, type)) : undefined;
        view.name = (value.name || '').trim();
        view.isMongo = type === EInstanceType.MONGO_DB;
        view.isRenamed = this.data?.mode === EFormMode.EDIT && !!this.saved?.name && !!view.name && view.name !== this.saved.name;

        // The key the instance was saved with, when the secret does not have it any more (dropMissingKeys) : named
        // next to its field until another one is picked.
        const missing = (prop: string, keys: IBaseDropdown[]): string => {
            const key: string = (<any>this.saved)?.[prop];
            return this.areKeysLoaded && key && !(<any>value)[prop] && !_.find(keys, { value: key }) ? key : '';
        };
        view.missing = {
            [IInstanceProps.connectionString]: missing(IInstanceProps.connectionString, this.connectionStringSecrets),
            [IInstanceProps.connectionStringSandbox]: missing(IInstanceProps.connectionStringSandbox, this.connectionStringSecrets),
        };

        const labels: [string, string][] = [
            [IInstanceProps.type, 'Database Type'],
            [IInstanceProps.name, 'Instance Name'],
            [IInstanceProps.connectionString, 'Connection String'],
            [IInstanceProps.maxPoolConnections, 'Max Pool Connections'],
        ];
        const invalid = labels.filter(([prop]) => this.form.get(prop).invalid);
        view.todo = invalid.map(([, label]) => label);
        view.todoLabel = invalid.every(([prop]) => this.form.get(prop).hasError('required')) ? 'To fill' : 'To fix';
    }

    /**
     * An input shows its error once it was typed in. The name has the focus when the form opens, so "touched" would
     * turn it red as soon as a database is clicked : what is still empty is listed in the footer instead.
     */
    invalid(prop: string): boolean {
        const control = this.form.get(prop);
        return control.invalid && control.dirty;
    }

    get nameError(): string {
        return this.form.get(IInstanceProps.name).hasError('pattern') ? 'Only letters, digits, spaces, _ and - are allowed.' : 'Please provide instance name.';
    }

    get poolError(): string {
        return this.form.get(IInstanceProps.maxPoolConnections).hasError('min') ? `Please provide ${minPoolConnections} or more.` : 'Please provide max pool connections.';
    }

    /** "common.connectionString." of "common.connectionString.postgresql" : shown quieter than the last name. */
    keyPath(key: string): string {
        const text = String(key || '');
        return text.substring(0, text.lastIndexOf('.') + 1);
    }

    keyName(key: string): string {
        const text = String(key || '');
        return text.substring(text.lastIndexOf('.') + 1);
    }

    trackByType(index: number, type: IInstanceTypeView) {
        return type.value;
    }

    // </editor-fold>

    private resetTest() {
        this.instanceTested = false;
        this.isFromMarkTested = false;
        if (this.test.state !== 'idle') this.test = { state: 'idle' };
    }

    async testInstance(save?: boolean) {
        this.loading.form = true;
        this.test = {
            state: 'testing',
            forSave: save,
        };
        const startedAt = Date.now();
        const failFunction = (resp: IAPIResponse<any>) => {
            this.instanceTested = false;
            this.isFromMarkTested = false;
            // The answer stays in the dialog, next to what has to be fixed : a toast is gone before it is read.
            this.test = {
                state: 'failed',
                message: _.get(resp, 'errors[0].message', 'Unable to connect to the instance.'),
                forSave: save,
            };
            this.loading.form = false;
            if (this.body) this.body.nativeElement.scrollTop = 0;
        };
        try {
            const value: IInstance = this.form.value;
            value.user = this.authCS.gUser._id;
            value.isFromSaveInstance = save;
            if (this.data.mode === EFormMode.EDIT) value._id = this.data.formData._id;
            const resp: IAPIResponse<any> = await this.instanceS.testInstance(value).toPromise();
            if (resp.success && resp.data) {
                this.instanceTested = true;
                const millis = Date.now() - startedAt;
                const seconds = millis / 1000;
                this.test = {
                    state: 'ok',
                    // A quick server answers in milliseconds : "0.0 s" would read as no time at all
                    took: millis < 1000 ? `${millis} ms` : seconds < 10 ? `${seconds.toFixed(1)} s` : `${Math.round(seconds)} s`,
                    forSave: save,
                };
            } else failFunction(resp);
            this.loading.form = false;
        } catch (e) {
            failFunction(e.error);
        }
    }

    markInstanceTested() {
        this.instanceTested = true;
        this.isFromMarkTested = true;
    }

    async save() {
        if (this.loading.form || this.form.invalid) return;
        if (this.isFromMarkTested) {
            // no need to test instance, just save it. because it can be used in just git pull and we might want to just update it.
        } else {
            await this.testInstance(true);
            if (!this.instanceTested) return;
        }
        const formData: IInstance = this.form.getRawValue();
        formData.user = <any>this.authCS.getUserId();

        if (formData.type === EInstanceType.MONGO_DB) formData.maxPoolConnections = 10000; // just one is enough. We are not using this in backend for mongodb.

        try {
            this.loading.form = true;

            let res;
            if (this.data.mode === EFormMode.ADD) res = await this.instanceS.post<IInstance>(formData).toPromise();
            else if (this.data.mode === EFormMode.EDIT) {
                const updateMe = _.merge({}, this.data.formData, formData);
                res = await this.instanceS.put<IInstance>(this.data.formData._id, updateMe, { select: IModelBaseProps._id }).toPromise();
            }

            this.ns.showSuccess(`Instance ${this.data.mode === EFormMode.ADD ? 'added' : 'edited'} successfully.`);
            this.data.eventChannel.emit({
                action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
            });
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save instance.');
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
