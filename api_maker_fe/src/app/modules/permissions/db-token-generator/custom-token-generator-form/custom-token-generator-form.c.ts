import { Component, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { BASIC_INFO_LANGUAGE, BASIC_INFO_LOCKED_BY, CodeLanguageBinding, CodeLanguagesS } from '../../../../services/utils/code-languages.s';
import { MonacoEditorModalC } from '../../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.c';
import { EMonacoLanguage } from '../../../../enums/shared/EMonacoLanguage';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';
import { GeneralCS } from 'common/app/services/general-c.s';
import { MonacoCS } from 'common/app/services/monaco-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ISubscription } from 'rxjs-compat/Subscription';
import { ETokenGeneratorType, IAuthProvider } from 'src/app/interfaces/shared/models/IAuthProvider';
import { DBTokenGeneratorS } from 'src/app/services/models/db-token-generator.s';
import { InstanceS } from 'src/app/services/models/instance.s';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { environment } from '../../../../../environments/environment';
import { EAPICategory } from '../../../../enums/shared/EAPICategory';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { editor } from '../../../../../types/monaco/monaco';

import ICodeEditor = editor.ICodeEditor;
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { EGitSyncType } from 'src/app/enums/shared/git/EGitSyncType';

@Component({
    selector: 'app-custom-token-generator-form',
    templateUrl: './custom-token-generator-form.c.html',
})
export class CustomTokenGeneratorFormC implements OnInit, OnDestroy {
    EGitSyncType = EGitSyncType;
    @Input() data: IFormDataInstance<IAuthProvider>;

    loading = { form: false };
    EFormMode = EFormMode;
    subscriptions: ISubscription[] = [];

    editorBasicInfo: MonacoEditorProxy;
    editorTokenGenerator: MonacoEditorProxy;
    editorTokenValidator: MonacoEditorProxy;
    editorOptions: IStandaloneEditorConstructionOptions = {
        readOnly: false,
        language: 'typescript',
        contextmenu: true,
    };

    editorOptionsMonacoEditorModal: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: 'json',
        contextmenu: true,
    };

    @ViewChild('monacoEditorModalC') viewErrorModalC: MonacoEditorModalC;

    updateObj: IAuthProvider;
    lastError: Error;

    BE_HOST_PORT = environment.BE_HOST_PORT;
    shouldLoadMonacoEditor = false;

    constructor(private ns: NotificationCS,
                private dbTokenGeneratorS: DBTokenGeneratorS,
                public generalS: GeneralCS,
                public generalCS: GeneralCS,
                public instanceS: InstanceS,
                private authCS: AuthCS<IUser>,
                private codeLanguagesS: CodeLanguagesS,
                private monacoS: MonacoCS) {
        // The functions of a generator are written in the language of the generator. Its Basic Info is not one of
        // them : it is TypeScript, whatever that language is, and API Maker runs it itself when it is saved.
        this.code = this.codeLanguagesS.bind({
            parts: [
                {
                    editor: () => this.editorTokenGenerator,
                    category: EAPICategory.CUSTOM_TOKEN_GENERATOR_FUN,
                },
                {
                    editor: () => this.editorTokenValidator,
                    category: EAPICategory.CUSTOM_TOKEN_VALIDATOR_FUN,
                },
            ],
        });
    }

    /** The language the functions of the generator are written in, and the runtime which runs them. */
    code: CodeLanguageBinding;
    readonly BASIC_INFO_LANGUAGE = BASIC_INFO_LANGUAGE;
    readonly BASIC_INFO_LOCKED_BY = BASIC_INFO_LOCKED_BY;
    /** The tab which is open : the picker of the header is the one of its editor (0 = Basic Info). */
    activeTab = 0;

    ngOnInit(): void {
        this.subscriptions.push(this.data.eventChannel.subscribe(async (eventData: IEventData) => {
            if (!eventData) return;
            // This form only handles CUSTOM_TOKEN_GENERATOR. Skip events meant for the DB generator form.
            if (this.data.formData?.generatorType && this.data.formData.generatorType !== ETokenGeneratorType.CUSTOM_TOKEN_GENERATOR) return;

            if (eventData.action === EFormAction.OPEN_FORM_IN_EDIT_MODE || eventData.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                const userId = this.authCS.gUser._id;
                const guidPlusUser = `${this.data.formData.guid}:${userId}`;
                const res = await this.dbTokenGeneratorS.getById<IAuthProvider>(guidPlusUser).toPromise();
                this.updateObj = res.data;
                this.generalCS.setValueInEditor<CustomTokenGeneratorFormC>(this, 'editorBasicInfo', res.data?.dbTokenGeneratorCode || '');
                this.generalCS.setValueInEditor<CustomTokenGeneratorFormC>(this, 'editorTokenGenerator', res.data?.customTokenGeneratorFunCode || '');
                this.generalCS.setValueInEditor<CustomTokenGeneratorFormC>(this, 'editorTokenValidator', res.data?.customTokenValidatorFunCode || '');
                await this.code.load(res.data);
                await this.monacoS.loadTypesInMonaco(this.BE_HOST_PORT, this.authCS.getUserId(), {});
            } else if (eventData.action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
                const [basicRes, genRes, valRes] = await Promise.all([
                    this.instanceS.getDefaultContent(this.BE_HOST_PORT, EAPICategory.CUSTOM_TOKEN_GENERATOR_BASIC_INFO_JSON).toPromise(),
                    this.instanceS.getDefaultContent(this.BE_HOST_PORT, EAPICategory.CUSTOM_TOKEN_GENERATOR_FUN).toPromise(),
                    this.instanceS.getDefaultContent(this.BE_HOST_PORT, EAPICategory.CUSTOM_TOKEN_VALIDATOR_FUN).toPromise(),
                ]);
                this.generalCS.setValueInEditor<CustomTokenGeneratorFormC>(this, 'editorBasicInfo', (<any>basicRes).data);
                this.generalCS.setValueInEditor<CustomTokenGeneratorFormC>(this, 'editorTokenGenerator', (<any>genRes).data);
                this.generalCS.setValueInEditor<CustomTokenGeneratorFormC>(this, 'editorTokenValidator', (<any>valRes).data);
                await this.code.load();
                this.updateObj = <IAuthProvider>{};
            }
        }));
    }

    showModal() {
        this.lastError = undefined;
        this.shouldLoadMonacoEditor = true;
        setTimeout(() => {
            $('#idCustomTokenGeneratorForm').modal('show');
        }, 100);
    }

    hideModal() {
        $('#idCustomTokenGeneratorForm').modal('hide');
    }

    async save() {
        const saveMe: IAuthProvider = <IAuthProvider>Object.assign({}, this.updateObj || {});
        saveMe.user = <any>this.authCS.getUserId();
        saveMe.generatorType = ETokenGeneratorType.CUSTOM_TOKEN_GENERATOR;
        saveMe.dbTokenGeneratorCode = this.editorBasicInfo.getValue();
        saveMe.customTokenGeneratorFunCode = this.editorTokenGenerator.getValue();
        saveMe.customTokenValidatorFunCode = this.editorTokenValidator.getValue();
        this.code.save(saveMe);

        try {
            this.loading.form = true;
            this.lastError = undefined;

            let res;
            if (this.data.mode === EFormMode.ADD) res = await this.dbTokenGeneratorS.post<IAuthProvider>(saveMe).toPromise();
            else if (this.data.mode === EFormMode.EDIT) res = await this.dbTokenGeneratorS.replace<IAuthProvider>(saveMe._id, saveMe, { select: IModelBaseProps._id }).toPromise();

            this.ns.showSuccess(this.data.mode === EFormMode.ADD ? 'Saved successfully.' : 'Updated successfully.');
            this.data.eventChannel.emit({
                action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
            });
            this.loading.form = false;
        } catch (e) {
            const friendly = this.toFriendlyError(e);
            if (friendly) this.ns.showError(friendly);
            else this.ns.showErrorMessageFromErrorObject(e);
            this.loading.form = false;
            this.lastError = e.error;
        }
    }

    private toFriendlyError(e: any): string | null {
        const raw: string = e?.error?.errors?.[0]?.message || e?.error?.message || e?.message || '';
        if (!raw) return null;
        if (raw.includes('E11000') && raw.includes('name_user_token_generators_i1')) {
            const match = raw.match(/name:\s*"([^"]+)"/);
            const dupName = match ? match[1] : '';
            return dupName
                ? `A token generator named "${dupName}" already exists. Please choose a different name.`
                : 'A token generator with this name already exists. Please choose a different name.';
        }
        if (raw.includes('E11000')) return 'This record conflicts with an existing one (duplicate key).';
        return null;
    }

    viewError() {
        if (!this.lastError) return;
        this.viewErrorModalC.showModal(this.generalS.stringify(this.lastError), EMonacoLanguage.json);
    }

    async editorGeneratedBasicInfo(editor) {
        this.editorBasicInfo = editor;
        // The editor holds settings (`typesFor="settings"`) : it asks for its own types, the ones of what settings find.
        this.monacoS.addSaveCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (this.data.mode !== EFormMode.VIEW) this.save();
        });
    }

    async editorGeneratedTokenGenerator(editor) {
        this.editorTokenGenerator = editor;
        this.code.applyEditor().then();
        await this.monacoS.loadSchemaEditorSettings(this.BE_HOST_PORT, this.authCS.getUserId(), null);
        this.monacoS.addSaveCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (this.data.mode !== EFormMode.VIEW) this.save();
        });
    }

    async editorGeneratedTokenValidator(editor) {
        this.editorTokenValidator = editor;
        this.code.applyEditor().then();
        await this.monacoS.loadSchemaEditorSettings(this.BE_HOST_PORT, this.authCS.getUserId(), null);
        this.monacoS.addSaveCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (this.data.mode !== EFormMode.VIEW) this.save();
        });
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
