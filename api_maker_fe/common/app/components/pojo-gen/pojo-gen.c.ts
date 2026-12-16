import { HttpClient } from '@angular/common/http';
import { ChangeDetectionStrategy, ChangeDetectorRef, Component, Input, OnDestroy, OnInit } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ISubscription } from 'rxjs-compat/Subscription';
import { IAPIResponse } from '../../../assets/schema-types/types';
import { IItemInterface } from '../../interfaces/shared/IItemInterface';
import { DataProviderCS } from '../../services/data-provider-c.s';
import { FEStoreCS } from '../../services/fe-store-c.s';
import { MonacoEditorProxy } from '../../interfaces/shared/MonacoEditorProxy';

@Component({
    selector: 'app-modal-pojo-gen',
    templateUrl: './pojo-gen.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class PojoGenC implements OnInit, OnDestroy {
    @Input('HOST_PORT') HOST_PORT: string;

    loading = { form: false };
    subscriptions: ISubscription[] = [];
    json: any;
    editorModel: MonacoEditorProxy;
    editorJson: MonacoEditorProxy;
    editorOptionsJson = <any>{
        readOnly: false,
        language: 'json',
        contextmenu: false,
    };

    editorOptionsModel = <any>{
        readOnly: true,
        language: 'json',
        contextmenu: false,
    };

    data = {
        modelName: 'MyClass',
    };

    rows: IItemInterface[] = [];
    selectedRows: IItemInterface[] = [];
    selectedItem: IItemInterface;
    gridKey = 'id';

    constructor(
        private http: HttpClient,
        private generalS: GeneralCS,
        private notificationS: NotificationCS,
        private dataProviderCS: DataProviderCS,
        private feStoreCS: FEStoreCS,
        public cd: ChangeDetectorRef,
    ) {
    }

    ngOnInit(): void {
        this.rows = this.dataProviderCS.getQuickTypeLanguages();
        this.selectedItem = this.rows[0];
        this.selectedRows.push(this.selectedItem.id);
    }

    async copyModel() {
        await navigator.clipboard.writeText(this.editorModel.getValue());
        this.hideModal();
        this.notificationS.showSuccess('Generated model copied to clipboard.');
    }

    showModal(json: any, modelName: string) {
        this.json = json;
        this.data.modelName = modelName;
        this.editorJson.setValue(JSON.stringify(this.json, null, 4));
        this.generateModel();
        this.cd.detectChanges();
        $('#idPojoGenerationModal').modal('show');
    }

    hideModal() {
        $('#idPojoGenerationModal').modal('hide');
    }

    async languageSelected() {
        this.selectedItem = this.selectedRows[0];
        await this.generateModel();
    }

    async generateModel() {
        let editorValueInJSON;

        try {
            editorValueInJSON = JSON.parse(this.editorJson.getValue());
        } catch (e) {
            this.notificationS.showError('Unable to convert editor value to JSON. Make sure it is valid JSON');
            this.editorModel.setValue('');
            return;
        }

        const body = {
            language: this.selectedItem.name,
            className: this.data.modelName,
            json: editorValueInJSON,
        };
        this.editorOptionsModel.language = this.selectedItem.data;
        this.editorOptionsModel = JSON.parse(JSON.stringify(this.editorOptionsModel)); // set new object to detect changes.
        try {
            const resp: IAPIResponse<string[]> = <any>await this.feStoreCS.getModelFromJSON(this.HOST_PORT, body).toPromise();
            if (resp.success) this.editorModel.setValue(resp.data.join('\n'));
            else this.notificationS.showError(resp.errors[0].message);
        } catch (e) {
            this.notificationS.showError('Error occurred.');
        }
    }

    async jsonChanged() {
        await this.generateModel();
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
