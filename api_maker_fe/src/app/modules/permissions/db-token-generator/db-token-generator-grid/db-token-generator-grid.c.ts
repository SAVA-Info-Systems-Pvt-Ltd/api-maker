import { ChangeDetectorRef, Component, EventEmitter, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { confirmDelete } from 'common/app/utils/confirm-message';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EAPICategory } from 'src/app/enums/shared/EAPICategory';
import { ETokenGeneratorType, IAuthProvider, IAuthProvider_P } from 'src/app/interfaces/shared/models/IAuthProvider';
import { DBTokenGeneratorS } from 'src/app/services/models/db-token-generator.s';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { IQueryFormat } from '../../../../../assets/schema-types/types';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { CustomTokenGeneratorFormC } from '../custom-token-generator-form/custom-token-generator-form.c';
import { DBTokenGeneratorFormC } from '../db-token-generator-form/db-token-generator-form.c';

@Component({
    selector: 'app-db-token-generator-grid',
    templateUrl: './db-token-generator-grid.c.html',
    styles: [`
        .db-token-copy-cell .db-token-copy-icon {
            opacity: 0;
            transition: opacity 0.15s ease-in-out;
        }
        .db-token-copy-cell:hover .db-token-copy-icon {
            opacity: 1;
        }
        .db-token-copy-cell .db-token-copy-icon:hover {
            color: var(--am-blue-52);
        }
    `],
})
export class DBTokenGeneratorGridC implements OnInit, OnDestroy {
    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<IAuthProvider> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    rows: IAuthProvider[] = [];
    rowsMap: { [_id: string]: IAuthProvider } = {};
    selectedRows: IAuthProvider[] = [];
    gridKey = IModelBaseProps._id;

    ETokenGeneratorType = ETokenGeneratorType;
    EAPICategory = EAPICategory;

    @ViewChild('dbTokenGeneratorFormC') dbTokenGeneratorFormC: DBTokenGeneratorFormC;
    @ViewChild('customTokenGeneratorFormC') customTokenGeneratorFormC: CustomTokenGeneratorFormC;

    constructor(
        private dbTokenGeneratorS: DBTokenGeneratorS,
        public generalS: GeneralCS,
        private notificationS: NotificationCS,
        public authCS: AuthCS<IUser>,
        public cd: ChangeDetectorRef,
        private confirmationService: ConfirmationService,
    ) {
    }

    ngOnInit(): void {
        this.loadGridData();
        this.subscriptions.push(this.data.eventChannel.subscribe((_data: IEventData) => {
            this.dbTokenGeneratorFormC.hideModal();
            this.customTokenGeneratorFormC?.hideModal();
            this.loadGridData();
        }));
        this.generalS.setNewTitle('Auth Providers');
    }

    private getFormComponentForType(type: ETokenGeneratorType) {
        return type === ETokenGeneratorType.CUSTOM_TOKEN_GENERATOR ? this.customTokenGeneratorFormC : this.dbTokenGeneratorFormC;
    }

    loadGridData() {
        this.loading.grid = true;
        const query: IQueryFormat = {
            find: <IAuthProvider_P>{
                user: this.authCS.getUserId(),
                active: true,
            },
        };
        this.subscriptions.push(this.dbTokenGeneratorS.query<IAuthProvider[]>(query).subscribe((res) => {
            if (res.success) {
                this.selectedRows = [];
                this.rows = res.data || [];
                this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
            } else {
                this.rows = [];
                this.rowsMap = {};
                this.selectedRows = [];
            }
            this.loading.grid = false;
            this.cd.detectChanges();
        }));
    }

    addDBTokenGenerator() {
        this.data.formData = <IAuthProvider>{ generatorType: ETokenGeneratorType.DB_TOKEN_GENERATOR };
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.dbTokenGeneratorFormC.showModal();
    }

    addCustomTokenGenerator() {
        this.data.formData = <IAuthProvider>{ generatorType: ETokenGeneratorType.CUSTOM_TOKEN_GENERATOR };
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.customTokenGeneratorFormC.showModal();
    }

    private addThirdPartyTokenGenerator(generatorType: ETokenGeneratorType) {
        this.data.formData = <IAuthProvider>{ generatorType };
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.dbTokenGeneratorFormC.showModal();
    }

    addAWSTokenGenerator() { this.addThirdPartyTokenGenerator(ETokenGeneratorType.AWS); }
    addAzureTokenGenerator() { this.addThirdPartyTokenGenerator(ETokenGeneratorType.AZURE); }
    addGoogleTokenGenerator() { this.addThirdPartyTokenGenerator(ETokenGeneratorType.GOOGLE); }

    edit() {
        if (!this.getSelectedRowId()) return;
        const row = this.rowsMap[this.getSelectedRowId()];
        this.data.formData = row;
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.getFormComponentForType(row.generatorType).showModal();
    }

    removePermanentDialog() {
        this.confirmationService.confirm({
            message: confirmDelete('DB token generator', this.rowsMap[this.getSelectedRowId()]?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        if (!this.getSelectedRowId()) return;
        this.loading.grid = true;
        try {
            const guidPlusUser = `${this.getSelectedRowGuid()}:${this.authCS.gUser._id}`;
            const res = await this.dbTokenGeneratorS.permanentDelete<IAuthProvider>(guidPlusUser).toPromise();
            if (res.success) {
                this.notificationS.showSuccess('Deleted successfully.');
                this.selectedRows = [];
                this.loadGridData();
            } else {
                this.notificationS.showErrorFromResponse(res, 'Unable to delete.');
            }
        } catch (e) {
            this.notificationS.showError('Unable to delete.');
        }
        this.loading.grid = false;
    }

    async clone() {
        if (!this.getSelectedRowId()) return;
        this.loading.grid = true;
        try {
            const full = (await this.dbTokenGeneratorS.getById<IAuthProvider>(this.getSelectedRowId()).toPromise()).data;
            const cloned: IAuthProvider_P = JSON.parse(JSON.stringify(full));
            const originalName = cloned.name;
            delete cloned._id;
            delete cloned.guid;
            delete cloned.createdAt;
            delete cloned.updatedAt;
            const newName = `${originalName} Copy`;
            cloned.name = newName;
            if (cloned.dbTokenGeneratorCode && originalName) {
                cloned.dbTokenGeneratorCode = cloned.dbTokenGeneratorCode
                    .replace(`name: '${originalName}'`, `name: '${newName}'`)
                    .replace(`name: "${originalName}"`, `name: '${newName}'`);
            }
            const res = await this.dbTokenGeneratorS.post<IAuthProvider>(<any>cloned).toPromise();
            if (res.success) {
                this.notificationS.showSuccess('Cloned successfully.');
                this.selectedRows = [];
                this.loadGridData();
            } else {
                this.notificationS.showErrorFromResponse(res, 'Unable to clone.');
            }
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
        }
        this.loading.grid = false;
    }

    dblClickGrid() {
        setTimeout(() => this.edit(), 10);
    }

    async copyValue(event: MouseEvent, value: string) {
        event.stopPropagation();
        if (!value) return;
        const ok = await this.generalS.copyToClipboard(value);
        if (ok) this.notificationS.showSuccess(`Copied "${value}" to clipboard.`);
        else this.notificationS.showError('Unable to copy to clipboard.');
    }

    getSelectedRowId() {
        return this.selectedRows?.[0]?._id;
    }

    getSelectedRowGuid() {
        return this.selectedRows?.[0]?.guid;
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
