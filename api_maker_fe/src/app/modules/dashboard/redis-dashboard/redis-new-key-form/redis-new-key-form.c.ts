import { Component, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ISubscription } from 'rxjs-compat/Subscription';
import { MonacoEditorModalC } from '../../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.c';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { MonacoCS } from '../../../../../../common/app/services/monaco-c.s';
import { environment } from '../../../../../environments/environment';
import { EMonacoLanguage } from '../../../../enums/shared/EMonacoLanguage';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { InstanceS } from '../../../../services/models/instance.s';
import { ConstantsS } from '../../../../services/utils/constants.s';
import { editor } from '../../../../../types/monaco/monaco';
import ICodeEditor = editor.ICodeEditor;
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';

@Component({
    selector: 'app-redis-new-key-form',
    templateUrl: './redis-new-key-form.c.html',
})
export class RedisNewKeyFormC implements OnInit, OnDestroy {
    @Input() data: IFormDataInstance<any>;

    loading = { form: false };
    EFormMode = EFormMode;
    form: FormGroup;
    subscriptions: ISubscription[] = [];

    // monaco editor variables
    editorRedis: MonacoEditorProxy;
    editorOptionsRedis: IStandaloneEditorConstructionOptions = {
        readOnly: false,
        language: 'json',
        contextmenu: true,
    };

    lastError: Error;
    editorOptionsMonacoEditorModal: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: 'json',
        contextmenu: true,
    };

    BE_HOST_PORT = environment.BE_HOST_PORT;
    @ViewChild('monacoEditorModalC') viewDockerfileModelC: MonacoEditorModalC;
    actualKeyData;

    constructor(private fb: FormBuilder,
                private ns: NotificationCS,
                private monacoS: MonacoCS,
                private instanceS: InstanceS,
                public constantsS: ConstantsS,
                private authCS: AuthCS<IUser>,
                public generalCS: GeneralCS) {
    }

    ngOnInit(): void {
        this.createForm();
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            this.form.enable();
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE) {
                this.actualKeyData = data;
                this.form.reset();
                this.form.get('ttl').setValue(this.actualKeyData.data.ttl);
                this.form.get('keyName').setValue(this.actualKeyData.data.keyName);
            } else if (data.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                this.form.reset();
                this.form.disable();
            } else if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
                this.form.reset();
                this.generalCS.setValueInEditor<RedisNewKeyFormC>(this, 'editorRedis', '{}');
            }
        }));
    }

    createForm() {
        this.form = this.fb.group({
            keyName: <any>[null, [Validators.required]],
            ttl: <any>[null, [Validators.required]],
        });
    }

    showModal() {
        this.lastError = undefined;
        $('#idNewKeyForm').modal('show');
    }

    hideModal() {
        $('#idNewKeyForm').modal('hide');
    }

    async save() {
        const formData: any = this.form.getRawValue();
        formData.redisCodeStr = this.editorRedis.getValue();
        try {
            this.loading.form = true;
            this.lastError = undefined;
            let res;
            if (this.data.mode === EFormMode.ADD) {
                res = await this.instanceS.saveRedisKeys(formData);
                this.ns.showSuccess(this.constantsS.redis.addSuccess);
                this.data.eventChannel.emit({
                    action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
                });
            } else if (this.data.mode === EFormMode.EDIT) {
                const body = {
                    keyName: this.actualKeyData.data.keyName,
                    redisCodeStr: this.actualKeyData.data.redisCodeStr,
                    ttl: this.form.get('ttl').value,
                };
                await this.instanceS.updateRedisKeys<any>(body);
                this.ns.showSuccess(this.constantsS.redis.editSuccess);
                this.data.eventChannel.emit({
                    action: EFormAction.UPDATED,
                    data: this.form.get('ttl').value,
                });
            }
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save redis key.');
            this.lastError = e.error;
        }
    }

    async editorGenerated(editor) {
        this.editorRedis = editor;
        await this.monacoS.loadSchemaEditorSettings(this.BE_HOST_PORT, this.authCS.getUserId(), null);
        this.monacoS.addSaveCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (this.form.valid) this.save();
        });
    }

    viewError() {
        this.viewDockerfileModelC.showModal(this.generalCS.stringify(this.lastError), EMonacoLanguage.json);
    }

    ngOnDestroy(): void {
        this.generalCS.unsubscribe(this.subscriptions);
    }
}
