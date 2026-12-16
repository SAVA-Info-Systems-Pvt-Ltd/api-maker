import { ChangeDetectorRef, Component, EventEmitter, Input, OnInit, Output } from '@angular/core';
import { InstanceS } from '../../../../src/app/services/models/instance.s';
import { EApiRequestBodyType, ESupportedAPIParamType, EType, ISupportedAPIParam } from '../../../assets/schema-types/types';
import { EConfirmationDialogStatus } from '../../enums/EConfirmationDialogStatus';
import { EGenerateJsonObjectType } from '../../enums/shared/EGenerateJson';
import { IUser } from '../../interfaces/shared/models/IUser';
import { IAPIListTab } from '../../interfaces/shared/pages/api-list/IAPIListTab';
import { AuthCS } from '../../services/auth-c.s';
import { FEStoreCS } from '../../services/fe-store-c.s';
import { GeneralCS } from '../../services/general-c.s';
import { MonacoCS } from '../../services/monaco-c.s';
import { NotificationCS } from '../../services/notification-c.s';
import { ParamFillerC } from '../param-filler/param-filler.c';
import { editor } from '../../../../src/types/monaco/monaco';
import ICodeEditor = editor.ICodeEditor;
import { MonacoEditorProxy } from '../../interfaces/shared/MonacoEditorProxy';

@Component({
    selector: 'app-body',
    templateUrl: './body.c.html',
})
export class BodyC implements OnInit {
    @Input('tab') set setTab(value) {
        if (!value) return;
        this.tab = value;
        this.tab.editorBody = this.editor;
    };

    @Input('HOST_PORT') HOST_PORT;
    @Output('bulkEditEvent') bulkEditEventEventEmitter = new EventEmitter<any>();
    @Output('testCode') testCode = new EventEmitter<any>();

    editor: MonacoEditorProxy;
    tab: IAPIListTab; // selected tab from tabsList
    EApiRequestBodyType = EApiRequestBodyType;
    EGenerateJsonObjectType = EGenerateJsonObjectType;
    editorOptionsBody = <any>{
        readOnly: false,
        language: 'json',
        contextmenu: true,
    };

    constructor(
        private authCS: AuthCS<IUser>,
        private notificationCS: NotificationCS,
        private monacoS: MonacoCS,
        private generalCS: GeneralCS,
        private instanceS: InstanceS,
        private feStoreCS: FEStoreCS,
        public cd: ChangeDetectorRef,
    ) {
    }

    ngOnInit() {
    }

    async reqBodyTypeChanged(type: EApiRequestBodyType) {
        if (type === EApiRequestBodyType.JSON || type === EApiRequestBodyType.TEXT) {
            this.generalCS.setValueInEditor<IAPIListTab>(this.tab, 'editorBody', this.tab.api.reqBody || '');
        }
    }

    beautifyJson() {
        if (this.editor) this.monacoS.formatDocument(this.editor);
    }

    async generatePayload(type: EGenerateJsonObjectType, rowsCount: number) {
        const api = this.tab.api;
        const editorBody: MonacoEditorProxy = this.tab.editorBody;

        const apiResp = await this.instanceS.generatePayloadForAPI({
            adminId: this.authCS.getUserId(),
            categoryId: this.tab.apiCategory.id,
            api: this.tab.api,
            type,
            rowsCount,
        }).toPromise();
        const editorValueObj = apiResp.data;

        if (editorValueObj) {
            if (api.requestBodyType === EApiRequestBodyType.JSON) {
                editorBody.setValue(JSON.stringify(editorValueObj, null, 4));
            } else if (api.requestBodyType === EApiRequestBodyType.FORM_DATA) {
                api.reqBodyFormData = [];
                for (const key in editorValueObj) {
                    const param: ISupportedAPIParam = {
                        name: key,
                        value: editorValueObj[key],
                        type: ESupportedAPIParamType.text,
                        required: false,
                        readonlyKey: false,
                        readonlyValue: false,
                    };
                    if (param.name === EType.file) param.type = ESupportedAPIParamType.file;
                    if (param.name === EType.files) param.type = ESupportedAPIParamType.files;
                    api.reqBodyFormData.push(param);
                }
            }
        }
    }

    async generatePayloadCustom() {
        this.notificationCS.dialog.confirm.message = 'How many rows do you want to generate?';
        this.notificationCS.dialog.confirm.confirmationDialogOpenedUserInput = true;
        const subscription = this.notificationCS.dialog.confirm.confirmationDialogStatusUserInput.subscribe(async (responseObj) => {
            if (responseObj.status === EConfirmationDialogStatus.YES) {
                if (responseObj?.amount === undefined || responseObj?.amount <= 0) {
                    subscription.unsubscribe();
                    return this.notificationCS.showError('Please provide amount.');
                }
                await this.generatePayload(EGenerateJsonObjectType.ARRAY, responseObj.amount);
            }
            this.cd.detectChanges();
            subscription.unsubscribe();
        });
    }

    editorGenerated(editor: MonacoEditorProxy) {
        this.tab.editorBody = this.editor = editor;
        this.monacoS.addRunCodeKeyBinding(editor, (ed: ICodeEditor) => {
            this.testCode.emit();
        });
    }

    editorBlur(bodyData: string) {
        this.tab.api.reqBody = bodyData;
    }

    bulkEditEvent(params, component: ParamFillerC) {
        this.bulkEditEventEventEmitter.emit({
            params,
            component,
        });
    }

    doNotSupportSingleObjectGenerateData(apiId) {
        return !(apiId === 'SCHEMA_POST_AGGREGATE'
            || apiId === 'REMOVE_REDIS_KEY'
            || apiId === 'SET_REDIS_KEY');
    }

    doNotSupportArrayGenerateData(apiId) {
        return !(apiId === 'SCHEMA_UPDATE_MANY'
            || apiId === 'SCHEMA_POST_COUNT'
            || apiId === 'SCHEMA_POST_QUERY_DELETE'
            || apiId === 'SCHEMA_POST_DISTINCT_QUERY'
            || apiId === 'SCHEMA_POST_QUERY'
            || apiId === 'ENCRYPT_DATA'
            || apiId === 'DECRYPT_DATA'
            || apiId === 'SCHEMA_POST_QUERY_STREAM');
    }
}
