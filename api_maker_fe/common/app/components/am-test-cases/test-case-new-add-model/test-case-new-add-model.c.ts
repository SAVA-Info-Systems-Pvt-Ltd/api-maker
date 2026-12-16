import { ChangeDetectionStrategy, ChangeDetectorRef, Component, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { ISubscription } from 'rxjs-compat/Subscription';
import { IModelBaseProps } from '../../../../assets/schema-types/InterfaceProps';
import { IQueryFormat } from '../../../../assets/schema-types/types';
import { EFormMode } from '../../../enums/EFormMode';
import { EAPICategory } from '../../../enums/shared/EAPICategory';
import { EMonacoLanguage } from '../../../enums/shared/EMonacoLanguage';
import { ETestCaseType } from '../../../enums/shared/ETestCaseType';
import { IItemInterface } from '../../../interfaces/shared/IItemInterface';
import { IAmTestCase, IAmTestCase_P } from '../../../interfaces/shared/models/IAmTestCase';
import { ICustomApi, ICustomApi_P, ICustomApi_S } from '../../../interfaces/shared/models/ICustomApi';
import { IUser } from '../../../interfaces/shared/models/IUser';
import { IUtilityClasses, IUtilityClasses_P, IUtilityClasses_S } from '../../../interfaces/shared/models/IUtilityClasses';
import { AuthCS } from '../../../services/auth-c.s';
import { ConstantsCS } from '../../../services/constants-c.s';
import { FEStoreCS } from '../../../services/fe-store-c.s';
import { GeneralCS } from '../../../services/general-c.s';
import { NotificationCS } from '../../../services/notification-c.s';
import { MonacoEditorModalC } from '../../monaco-editor-modal/monaco-editor-modal.c';
import { QuillEditorC } from '../../quill-editor/quill-editor.c';
import { TestCaseMocksEditorC } from '../test-case-mocks-editor/test-case-mocks-editor.c';
import { editor } from '../../../../../src/types/monaco/monaco';
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;

/** What a new test case starts as, in TypeScript : in another language the backend writes it (`get-default-content`). */
export const DEFAULT_TEST_CASE_CODE = `import * as T from 'types';
import * as db from 'db-interfaces';
import * as assert from 'node:assert';

module.exports = [{
    name: 'Test case name 1',
    code: async (g: T.IAMGlobal) => {
        assert.strictEqual(10, 10);
    }
}];`;

@Component({
    selector: 'app-test-case-new-add-model',
    templateUrl: './test-case-new-add-model.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class TestCaseNewAddModelC implements OnInit, OnDestroy {
    mode: EFormMode = EFormMode.ADD;
    @Input() projectType: string;
    @Input('hostAndPort') hostAndPort: string;
    loading = { form: false };
    EFormMode = EFormMode;
    subscriptions: ISubscription[] = [];
    formData: IAmTestCase;

    testCaseTypes = [];
    testItems: (ICustomApi_P & IUtilityClasses_P)[] = [];
    // testItemsVersions = [];

    model: IAmTestCase_P = {};

    callback: Function;

    editorOptionsMonacoEditorModalInAddNewTestcase: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: 'json',
        contextmenu: true,
    };

    lastErrorAddTestCase: Error;
    requestTab = { index: 0 };
    activeTabIndex = 0;

    tabIndexReq = {
        basicInfo: 0,
        mock: 1,
        description: 2,
    };

    EAPICategory = EAPICategory;
    ETestCaseType = ETestCaseType;

    @ViewChild('QuillEditorC') QuillEditorC: QuillEditorC;
    @ViewChild('viewDockerfileModelC') viewDockerfileModelC: MonacoEditorModalC;
    @ViewChild('mocksEditorC') mocksEditorC: TestCaseMocksEditorC;

    constructor(private ns: NotificationCS,
                public generalS: GeneralCS,
                public constantsCS: ConstantsCS,
                private authCS: AuthCS<IUser>,
                public feStoreCS: FEStoreCS,
                private cd: ChangeDetectorRef) {
    }

    /** "Mocks (2)" : the tab tells how many there are before it is opened. */
    get mocksTabHeader(): string {
        const count = this.mocksEditorC?.drafts.length || 0;
        return count ? `Mocks (${count})` : 'Mocks';
    }

    async ngOnInit() {
    }

    getDefaultTestCaseCode() {
        return DEFAULT_TEST_CASE_CODE;
    }

    /** `tabIndex` : the tab to open on (0 basic info, 1 mocks, 2 description). */
    async showModal(editId, callback, tabIndex: number = 0) {
        this.activeTabIndex = tabIndex;
        $(`#idAddTestCase`).modal('show');
        this.mocksEditorC.setMocks([]);
        this.lastErrorAddTestCase = undefined;
        if (editId.toString().length > 0) {
            this.formData = editId;
            await this.editForm(editId);
        } else {
            this.resetForm();
            await this.addForm();
        }
        this.callback = callback;
    }

    async addForm() {
        this.loading.form = true;
        this.mode = EFormMode.ADD;
        await this.loadTestCaseTypes();
        this.QuillEditorC.quill.setContents([
            { insert: '### API ' },
            {
                insert: 'Documentation',
                attributes: { bold: true },
            },
            { insert: '\n' },
        ]);
        this.loading.form = false;
    }

    hideModal() {
        $(`#idAddTestCase`).modal('hide');
    }

    async loadTestCaseTypes() {
        this.testCaseTypes = [];
        this.testCaseTypes = [{
            id: EAPICategory.CUSTOM_APIS,
            name: 'Custom APIs',
        }, {
            id: EAPICategory.UTILITY_CLASS,
            name: 'Utility Classes',
        }];
        this.model.testCaseType = this.testCaseTypes[0].id; // the dropdown binds the id (optionValue)
        await this.loadTestItems();
        this.cd.detectChanges();
    }

    async loadTestItems() {
        if (!<IItemInterface><any>this.model.testCaseType) {
            this.testItems = [];
            // this.testItemsVersions = [];
            this.model.customApiName = undefined;
            this.model.utilityClassName = undefined;
            // this.model.testItemVersion = undefined;
        }
        try {
            this.testItems = [];
            // @ts-ignore
            if (<IItemInterface><any>this.model.testCaseType === EAPICategory.CUSTOM_APIS) {
                const query: IQueryFormat = {
                    find: <ICustomApi_P>{
                        user: <any>this.authCS.getUserId(),
                        active: true,
                    },
                    select: <ICustomApi_S>{
                        name: 1,
                        versions: 1,
                        path: 1,
                        // The language and the runtime of the code : the dropdown shows them.
                        codeLanguage: 1,
                        codeRuntime: 1,
                    },
                    sort: <ICustomApi_S>{ name: 1 },
                };
                this.testItems = (<any>await this.feStoreCS.queryFunction(this.hostAndPort, query).toPromise()).data;
                if (this.testItems.length) {
                    const customApi: ICustomApi_P = this.testItems[0];
                    this.model.customApiName = customApi.name;
                }
                this.loading.form = false;
            } else if (this.model.testCaseType === ETestCaseType.UTILITY_CLASS) {
                const queryClasses: IQueryFormat = {
                    find: <IUtilityClasses_P>{
                        user: <any>this.authCS.getUserId(),
                        active: true,
                    },
                    select: <IUtilityClasses_S>{
                        name: 1,
                        versions: 1,
                        folderPath: 1,
                        // The language of the class : the dropdown shows it.
                        codeLanguage: 1,
                    },
                    sort: <IUtilityClasses_S>{
                        folderPath: 1,
                        name: 1,
                    },
                };
                this.testItems = (<any>await this.feStoreCS.queryUtilityClasses(this.hostAndPort, queryClasses).toPromise()).data;
                if (this.testItems.length) {
                    const customApi: IUtilityClasses_P = this.testItems[0];
                    this.model.utilityClassName = customApi.name;
                }
                this.loading.form = false;
            }

            for (const item of this.testItems) {
                // @ts-ignore
                if (<IItemInterface><any>this.model.testCaseType === EAPICategory.CUSTOM_APIS) {
                    // do nothing.
                } else { // @ts-ignore
                    if (<IItemInterface><any>this.model.testCaseType === EAPICategory.UTILITY_CLASS) { item.path = `${item.folderPath}`; }
                }
            }
        } catch (e) {
            this.ns.showErrorMessageFromErrorObject(e);
            this.testItems = [];
        }
        // await this.loadTestItemsVersions(this.model.testItemId);
        this.cd.detectChanges();
    }

    // loadTestItemsVersions(dataItem) {
    //     if (!this.model.testItemId?._id && this.model.testCaseType.id) {
    //         this.testItemsVersions = [];
    //         this.model.testItemVersion = undefined;
    //     }
    //     try {
    //         this.testItemsVersions = [];
    //         this.testItemsVersions = dataItem.versions;
    //         this.model.testItemVersion = this.testItemsVersions[0];
    //     } catch (e) {
    //         this.ns.showErrorMessageFromErrorObject(e);
    //         this.testItemsVersions = [];
    //     }
    //     this.loading.form = false;
    //     this.cd.detectChanges();
    // }

    viewError() {
        this.viewDockerfileModelC.showModal(this.generalS.stringify(this.lastErrorAddTestCase), EMonacoLanguage.json);
    }

    resetForm() {
        this.model = <IAmTestCase_P>{
            name: '',
            testCaseType: undefined,
            // testItemVersion: undefined,
            testItemId: undefined,
        };
        this.testItems = [];
        this.testCaseTypes = [];
        // this.testItemsVersions = [];
    }

    async editForm(data: IAmTestCase) {
        // const res = await this.feStoreCS.getByIdTestCases<IAmTestCase>(this.hostAndPort, this.formData._id).toPromise();
        // const resData: IAmTestCase = res.data;

        const resData: IAmTestCase = await this.feStoreCS.queryOneTestCase(this.hostAndPort, {
            find: <IAmTestCase_P>{
                guid: this.formData.guid,
                user: this.authCS.gUser._id,
            },
        });

        this.mode = EFormMode.EDIT;
        this.model.name = resData.name;
        this.testCaseTypes = [];
        this.testCaseTypes = [{
            id: EAPICategory.CUSTOM_APIS,
            name: 'Custom APIs',
        }, {
            id: EAPICategory.UTILITY_CLASS,
            name: 'Utility Classes',
        }];
        for (const i in this.testCaseTypes) {
            if (this.testCaseTypes[i].id === resData.testCaseType) {
                this.model.testCaseType = this.testCaseTypes[i].id;
            }
        }
        await this.loadTestItems();
        for (const i in this.testItems) {
            if (resData.customApiName) {
                const customApi: ICustomApi_P = this.testItems[i];
                if (customApi.name === resData.customApiName) {
                    this.model.dropdownTestItem = customApi.name; // the dropdown binds the name (optionValue)
                }
            } else if (resData.utilityClassName) {
                const utilityClass: IUtilityClasses_P = this.testItems[i];
                if (utilityClass.name === resData.utilityClassName) {
                    this.model.dropdownTestItem = utilityClass.name;
                }
            }
        }
        // for (const i in this.testItemsVersions) {
        //     if (this.testItemsVersions[i].version === data.testItemVersion) {
        //         this.model.testItemVersion = this.testItemsVersions[i];
        //     }
        // }
        this.QuillEditorC.setValue(resData.testCaseDescription);
        this.mocksEditorC.setMocks(resData.mocks || []);
        this.cd.detectChanges();
    }

    async save() {
        const collected = this.mocksEditorC.collect();
        if (collected.error) { // the tab shows the mock with the problem.
            this.activeTabIndex = this.tabIndexReq.mock;
            this.ns.showError(collected.error);
            this.cd.detectChanges();
            return;
        }
        const amTestCase: IAmTestCase = <any>{};
        amTestCase.name = this.model.name;
        amTestCase.user = <any>this.authCS.getUserId();
        amTestCase.testCaseDescription = this.QuillEditorC.getValue();
        // @ts-ignore
        amTestCase.testCaseType = <IItemInterface><any>this.model.testCaseType;

        if (amTestCase.testCaseType === ETestCaseType.CUSTOM_APIS) {
            amTestCase.customApiName = this.model.dropdownTestItem;
        } else if (amTestCase.testCaseType === ETestCaseType.UTILITY_CLASS) {
            amTestCase.utilityClassName = this.model.dropdownTestItem;
        }

        if (this.mode === EFormMode.ADD) amTestCase.testCaseCode = this.getDefaultTestCaseCode();
        // amTestCase.testItemVersion = this.model.testItemVersion?.version === '-1' ? 'Original' : this.model.testItemVersion?.version;
        amTestCase.mocks = collected.mocks;
        try {
            this.loading.form = true;
            this.lastErrorAddTestCase = undefined;
            let res;
            if (this.mode === EFormMode.ADD) res = await this.feStoreCS.postTestCases<IAmTestCase>(this.hostAndPort, amTestCase).toPromise();
            else if (this.mode === EFormMode.EDIT) res = await this.feStoreCS.putTestCases<IAmTestCase>(this.hostAndPort, this.formData._id, amTestCase, { select: IModelBaseProps._id }).toPromise();

            if (this.mode === EFormMode.ADD) this.ns.showSuccess(this.constantsCS.testCases.addSuccess);
            else this.ns.showSuccess(this.constantsCS.testCases.editSuccess);
            if (res.success) this.hideModal();
            this.callback(true);
            this.loading.form = false;
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save test case.');
            this.lastErrorAddTestCase = e.error;
            this.loading.form = false;
            this.callback(false);
        }
        this.cd.detectChanges();
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
