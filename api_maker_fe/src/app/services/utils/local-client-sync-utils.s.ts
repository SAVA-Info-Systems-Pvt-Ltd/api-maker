import { Injectable } from '@angular/core';
import { ApiCS } from '../../../../common/app/services/api-c.s';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { GeneralCS } from '../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../common/app/services/notification-c.s';
import { EAPICategory } from '../../enums/shared/EAPICategory';
import { IApiHook } from '../../interfaces/shared/models/IApiVersion';
import { IUser } from '../../interfaces/shared/models/IUser';
import { IAPIListTab } from '../../interfaces/shared/pages/api-list/IAPIListTab';
import { AmEventS } from '../models/am-event.s';
import { FunctionS } from '../models/function.s';
import { InstanceApiHooksS } from '../models/instance-api-hooks-s';
import { InstanceS } from '../models/instance.s';
import { SchedulerS } from '../models/scheduler.s';
import { SystemApiHooksS } from '../models/system-api-hooks-s';
import { WebSocketEventsS } from '../models/web-socket-events.s';
import { IAmTestCase } from '../../interfaces/shared/models/IAmTestCase';

import { IUtilityClasses } from '../../interfaces/shared/models/IUtilityClasses';
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';
import { isGitFolderOf, yamlScalar } from './git-folder-names';

/** The hook a file of code of the repository is the code of ([`LocalClientSyncUtilsS.hookOfFile`]). */
export interface IHookOfFile {
    /** The file is in the folder of the row of its hook (a repository written before) : the hook is known by its name. */
    ofRow: boolean;
    /** The folder of the hook, or of its row. */
    folder: string;
    /** The name of the file. */
    file: string;
    /** The id of the hook, as the YAML of its folder says it ("" when it is not known). */
    id: string;
    /** The name of the hook, as the YAML of its folder says it ("" when it is not known). */
    name: string;
    /** "pre-hooks" or "post-hooks". */
    hookType: string;
}

@Injectable({
    providedIn: 'root',
})
export class LocalClientSyncUtilsS {
    constructor(
        public authCS: AuthCS<IUser>,
        public apiCS: ApiCS,
        public functionS: FunctionS,
        public webSocketEventsS: WebSocketEventsS,
        public generalCS: GeneralCS,
        public notificationS: NotificationCS,
        public amEvents: AmEventS,
        public instanceApiHooksS: InstanceApiHooksS,
        public instanceS: InstanceS,
        public systemApiHooksS: SystemApiHooksS,
        public schedulerS: SchedulerS,
    ) {
    }

    VERSIONS = '/versions/';

    /** The extension of the files of code in the repository : TypeScript. */
    CODE_EXTENSIONS = ['.ts'];

    /**
     * The extension of a file of code, '' for any other file. "<name>.config.ts" holds the settings of an item, not its
     * code.
     */
    codeExtensionOf(filePath: string): string {
        if (/\.config\.[a-z]+$/.test(filePath) || filePath.endsWith('.d.ts')) return '';
        return this.CODE_EXTENSIONS.find(extension => filePath.endsWith(extension)) || '';
    }

    /**
     * Whether a file is the file of the code named so : "Hook_1.ts" of "Hook 1" (the name as a folder takes it), "Hook 1.ts"
     * in a repository written before.
     */
    isFileOf(fileName: string, name: string): boolean {
        const extension = this.codeExtensionOf(fileName);
        if (!extension) return false;
        return isGitFolderOf(fileName.slice(0, fileName.length - extension.length), name);
    }

    /** The parts of the path of the file of a hook : ".../pre-hooks/<hook>.ts". */
    hookSegments(filePath: string): string[] {
        return filePath.split('/');
    }

    dataChangedInDBCustomAPIs(filePath: string, tab: IAPIListTab, utf8Content: string) {
        /**
         * /repo/src/custom_apis/Hello_World/Hello_World.config.ts
         * /repo/src/custom_apis/Hello_World/Hello_World.docs.json
         * /repo/src/custom_apis/Hello_World/Hello_World.yaml
         * /repo/src/custom_apis/Hello_World/versions/1.0.0/Second_Version.ts
         * /repo/src/custom_apis/Hello_World/versions/-1/Original.ts

         * /repo/src/custom_apis/Hello_World/Hello_World.ts
         */
        if (tab.apiCategory.id === EAPICategory.CUSTOM_APIS) {
            if (!this.codeExtensionOf(filePath)) return;

            const fileNameSegments = filePath.split('/');
            let apiName = '';
            let versionFromPath = '';

            if (filePath.includes(this.VERSIONS)) {
                versionFromPath = fileNameSegments[fileNameSegments.length - 2];
                if (versionFromPath === 'Original') versionFromPath = '-1';
                apiName = fileNameSegments[fileNameSegments.length - 4];
            } else {
                apiName = fileNameSegments[fileNameSegments.length - 2];
                versionFromPath = '-1';
            }

            if (isGitFolderOf(apiName, tab.api.name)) {
                for (const versionObj of tab.api.codeVersions) {
                    if (versionObj.version === versionFromPath) versionObj.apiCodeStr = utf8Content;
                }
                if (tab.api.selectedVersion.version === versionFromPath) tab.editorCode.setValue(utf8Content);
            }
        }
    }

    dataChangedInDBMigrations(filePath: string, tab: IAPIListTab, utf8Content: string) {
        /**
         * /repo/src/database_migrations/Migration_1/Migration_1.ts
         * /repo/src/database_migrations/Migration_1/Migration_1.yaml
         */

        if (tab.apiCategory.id === EAPICategory.MIGRATION_SCRIPT) {
            if (!this.codeExtensionOf(filePath)) return;

            const fileNameSegments = filePath.split('/');
            const fileNameWithExt = fileNameSegments[fileNameSegments.length - 1];

            if (this.isFileOf(fileNameWithExt, tab.api.name)) {
                tab.api.code = utf8Content;
                tab.api.codeVersions[0].apiCodeStr = utf8Content;
                tab.editorCode.setValue(utf8Content);
            }
        }
    }

    dataChangedInProcessInitializers(filePath: string, tab: IAPIListTab, utf8Content: string) {
        /**
         * /repo/src/process_initializers/Process_init_1/Process_init_1.ts
         * /repo/src/process_initializers/Process_init_1/Process_init_1.yaml
         */
        if (tab.apiCategory.id === EAPICategory.PROCESS_INITIALIZER) {
            if (!this.codeExtensionOf(filePath)) return;

            const fileNameSegments = filePath.split('/');
            const fileNameWithExt = fileNameSegments[fileNameSegments.length - 1];

            if (this.isFileOf(fileNameWithExt, tab.api.name)) {
                tab.api.code = utf8Content;
                tab.api.selectedVersion.apiCodeStr = utf8Content;
                tab.editorCode.setValue(utf8Content);
            }
        }
    }

    /**
     * The hook a file of code of the repository is the code of. Every hook is a folder of its own
     * ("/repo/src/collection_hooks/Row_scope-customers/Row_scope-customers.ts") : what the YAML of the folder says of
     * it (its id, its name, its list) is read from the same change ("readText"). A repository written before has the
     * hooks of a row in the folder of the row ("/repo/src/Collection hooks/<row>/pre-hooks/<hook>.ts") : "ofRow", the
     * hook is known by the name of its file. Null for any other file.
     */
    hookOfFile(filePath: string, readText?: (path: string) => string | undefined): IHookOfFile | null {
        if (!this.codeExtensionOf(filePath)) return null;
        const segments = this.hookSegments(filePath);
        const file = segments[segments.length - 1];
        const parent = segments[segments.length - 2];
        if (parent === 'pre-hooks' || parent === 'post-hooks') {
            return { ofRow: true, folder: segments[segments.length - 3], file, id: '', name: '', hookType: parent };
        }
        // "/repo/src/<part>/<hook>/<file>" : the file of a hook in the folder of its hook.
        if (segments.length !== 6 || segments[2] !== 'src') return null;
        const yaml = readText?.(`${segments.slice(0, 5).join('/')}/${parent}.yaml`) || '';
        return {
            ofRow: false,
            folder: parent,
            file,
            id: yamlScalar(yaml, '_id'),
            name: yamlScalar(yaml, 'name'),
            hookType: yamlScalar(yaml, 'hookType') === 'post' ? 'post-hooks' : 'pre-hooks',
        };
    }

    /** Whether a hook of the page (its id, its name) is the one a file is the code of ([`hookOfFile`]). */
    isHookOf(hook: IHookOfFile, named: { _id?: string; name?: string }): boolean {
        if (!named) return false;
        if (hook.ofRow) return this.isFileOf(hook.file, named.name);
        if (hook.id && named._id) return hook.id === named._id;
        return hook.name ? hook.name === named.name : isGitFolderOf(hook.folder, named.name);
    }

    /**
     * The code of a hook of an API (the tab of an API which tries its hooks), changed : in its list, and in the editor
     * when it is the hook which is tried. It changes a hook even if it is not visible, the dropdown does not ask again.
     */
    private codeOfHookOfApi(hook: IHookOfFile, tab: IAPIListTab, utf8Content: string) {
        const hooksArr: IApiHook[] = (hook.hookType === 'post-hooks' ? tab.api?.selectedVersion?.postHooks : tab.api?.selectedVersion?.preHooks) || [];
        for (const hookObj of hooksArr) {
            if (this.isHookOf(hook, hookObj)) hookObj.hookCode = utf8Content;
        }
        const tried = tab.api?.selectedVersionHook;
        if (tried && tried.hookType === hook.hookType && this.isHookOf(hook, tried)) {
            tried.hookCode = utf8Content;
            tab.editorCode.setValue(utf8Content);
        }
    }

    dataChangedInInstanceApiHooks(filePath: string, tab: IAPIListTab, utf8Content: string, readText?: (path: string) => string | undefined) {
        /**
         * /repo/src/instance_api_hooks/Only_mine/Only_mine.yaml
         * /repo/src/instance_api_hooks/Only_mine/Only_mine.ts
         *
         * Before every hook had a folder of its own :
         * /repo/src/Instance API hooks/mongodb -- test -- default -- GEN_GET_ALL/pre-hooks/Hook 1.ts
         */
        if (tab.apiCategory.id !== EAPICategory.INSTANCES || !tab.testHook) return;
        const hook = this.hookOfFile(filePath, readText);
        if (!hook) return;
        // A folder of a row is named by the place of the row, as a folder takes that name.
        if (hook.ofRow && !isGitFolderOf(hook.folder, `${tab.api.instanceName} -- ${tab.api.databaseName} -- ${tab.api.collectionName} -- ${tab.api.id}`)) return;
        this.codeOfHookOfApi(hook, tab, utf8Content);
    }

    dataChangedInSystemApiHooks(filePath: string, tab: IAPIListTab, utf8Content: string, readText?: (path: string) => string | undefined) {
        /**
         * /repo/src/system_api_hooks/Encrypt_data_pre_hook_1/Encrypt_data_pre_hook_1.yaml
         * /repo/src/system_api_hooks/Encrypt_data_pre_hook_1/Encrypt_data_pre_hook_1.ts
         *
         * Before every hook had a folder of its own :
         * /repo/src/System API hooks/ENCRYPT_DATA/pre-hooks/Encrypt data pre hook 1.ts
         */
        if (tab.apiCategory.id !== EAPICategory.SYSTEM_APIS) return;
        const hook = this.hookOfFile(filePath, readText);
        if (!hook) return;
        if (hook.ofRow && !isGitFolderOf(hook.folder, tab.api.id)) return;
        this.codeOfHookOfApi(hook, tab, utf8Content);
    }

    dataChangedInEvents(filePath: string, tab: IAPIListTab, utf8Content: string) {
        /**
         * /repo/src/Events/test - event/listeners/One/versions/1.0.0/1.0.0.ts
         * /repo/src/Events/test - event/listeners/One/versions/-1/Original.ts
         * /repo/src/Events/test - event/listeners/Two/versions/-1/Original.ts
         * /repo/src/Events/test - event/test - event.yaml
         *
         * /repo/src/Events/test - event/listeners/Two/Two.ts
         */
        if (tab.apiCategory.id === EAPICategory.EVENTS) {
            if (!this.codeExtensionOf(filePath)) return;

            const fileNameSegments = filePath.split('/');
            let versionFromPath = '';
            let listenerName = '';
            let eventName = '';

            if (filePath.includes(this.VERSIONS)) {
                versionFromPath = fileNameSegments[fileNameSegments.length - 2];
                if (versionFromPath === 'Original') versionFromPath = '-1';
                listenerName = fileNameSegments[fileNameSegments.length - 4];
                eventName = fileNameSegments[fileNameSegments.length - 6];
            } else {
                listenerName = fileNameSegments[fileNameSegments.length - 2];
                eventName = fileNameSegments[fileNameSegments.length - 4];
                versionFromPath = '-1';
            }

            // The folder of an event is its name with " - " for "/" ; the folder of a listener is its name.
            if (isGitFolderOf(eventName, (tab.api.eventName || '').replace(/\//g, ' - ')) && isGitFolderOf(listenerName, tab.api.eventListenerName)) {
                for (const versionObj of tab.api.codeVersions) {
                    if (versionObj.version === versionFromPath) versionObj.apiCodeStr = utf8Content;
                }
                if (tab.api.selectedVersion.version === versionFromPath) tab.editorCode.setValue(utf8Content);
            }
        }
    }

    /**
     * The code of the hook the tab shows (the list of the hooks of an instance, a database or a table), changed : in
     * the editor. "rowFolder" is the folder of the row of the hooks of the tab, as a repository written before named it.
     */
    private codeOfListedHook(hook: IHookOfFile, tab: IAPIListTab, utf8Content: string, rowFolder: string) {
        const hookTypeCompare = hook.hookType === 'post-hooks' ? 'post' : 'pre';
        if (!tab.api || tab.insDbColHookType !== hookTypeCompare) return;
        if (hook.ofRow && !isGitFolderOf(hook.folder, rowFolder)) return;
        if (!this.isHookOf(hook, tab.api)) return;
        tab.api.codeVersions[0].apiCodeStr = utf8Content;
        tab.editorCode.setValue(utf8Content);
        tab.api.code = utf8Content;
    }

    dataChangedInInstanceHooks(filePath: string, tab: IAPIListTab, utf8Content: string, readText?: (path: string) => string | undefined) {
        /**
         * /repo/src/instance_hooks/Check_access/Check_access.yaml
         * /repo/src/instance_hooks/Check_access/Check_access.ts
         *
         * Before every hook had a folder of its own :
         * /repo/src/Instance hooks/mongodb/pre-hooks/Mongodb instance pre hook.ts
         */
        if (tab.apiCategory.id !== EAPICategory.INSTANCE_HOOKS) return;
        const hook = this.hookOfFile(filePath, readText);
        if (hook) this.codeOfListedHook(hook, tab, utf8Content, tab.instance?.name);
    }

    dataChangedInDatabaseHooks(filePath: string, tab: IAPIListTab, utf8Content: string, readText?: (path: string) => string | undefined) {
        /**
         * /repo/src/database_hooks/Check_access/Check_access.yaml
         * /repo/src/database_hooks/Check_access/Check_access.ts
         *
         * Before every hook had a folder of its own :
         * /repo/src/Database hooks/mongodb -- test/pre-hooks/database pre hook 1.ts
         */
        if (tab.apiCategory.id !== EAPICategory.DATABASE_HOOKS) return;
        const hook = this.hookOfFile(filePath, readText);
        if (hook) this.codeOfListedHook(hook, tab, utf8Content, `${tab.instance?.name} -- ${tab.database?.db}`);
    }

    dataChangedInCollectionHooks(filePath: string, tab: IAPIListTab, utf8Content: string, readText?: (path: string) => string | undefined) {
        /**
         * /repo/src/collection_hooks/Row_scope-customers/Row_scope-customers.yaml
         * /repo/src/collection_hooks/Row_scope-customers/Row_scope-customers.ts
         * /repo/src/collection_hooks/Check_access--orders/Check_access--orders.ts : a second hook of that name
         *
         * Before every hook had a folder of its own :
         * /repo/src/Collection hooks/mongodb -- test -- default/pre-hooks/collection pre hook 1.ts
         */
        if (tab.apiCategory.id !== EAPICategory.COLLECTION_HOOKS) return;
        const hook = this.hookOfFile(filePath, readText);
        if (hook) this.codeOfListedHook(hook, tab, utf8Content, `${tab.instance?.name} -- ${tab.database?.db} -- ${tab.collection?.name}`);
    }

    dataChangedInSchedulers(filePath: string, tab: IAPIListTab, utf8Content: string) {
        /**
         * /repo/src/schedulers/Scheduler_1/Scheduler_1.yaml
         * /repo/src/schedulers/Scheduler_1/versions/-1/Original.ts
         *
         * /repo/src/schedulers/Scheduler_1/Scheduler_1.ts
         */

        if (tab.apiCategory.id === EAPICategory.SCHEDULERS) {
            if (!this.codeExtensionOf(filePath)) return;

            const fileNameSegments = filePath.split('/');
            let apiName = '';
            let versionFromPath = '';

            if (filePath.includes(this.VERSIONS)) {
                versionFromPath = fileNameSegments[fileNameSegments.length - 2];
                if (versionFromPath === 'Original') versionFromPath = '-1';
                apiName = fileNameSegments[fileNameSegments.length - 4];
            } else {
                apiName = fileNameSegments[fileNameSegments.length - 2];
                versionFromPath = '-1';
            }

            if (isGitFolderOf(apiName, tab.api.name)) {
                for (const versionObj of tab.api.codeVersions) {
                    if (versionObj.version === versionFromPath) versionObj.apiCodeStr = utf8Content;
                }
                if (tab.api.selectedVersion.version === versionFromPath) tab.editorCode.setValue(utf8Content);
            }
        }
    }

    dataChangedInTestCases(filePath: string, utf8Content: string, testCase: IAmTestCase, editor: MonacoEditorProxy) {
        /**
         * /repo/src/test_cases/test1/test1.ts
         * /repo/src/test_cases/test1/test1.yaml
         */

        if (!this.codeExtensionOf(filePath)) return;

        const fileNameSegments = filePath.split('/');
        const testCaseName = fileNameSegments[fileNameSegments.length - 2];

        if (isGitFolderOf(testCaseName, testCase.name)) {
            editor.setValue(utf8Content);
            testCase.testCaseCode = utf8Content;
        }
    }

    dataChangedInUtilityClasses(filePath: string, tab: IAPIListTab, utf8Content: string) {
        /**
         * /repo/src/utility_classes/utils---GeneralUtils/GeneralUtils.yaml
         * /repo/src/utility_classes/utils---GeneralUtils/versions/1.0.0/Second Utils.ts
         * /repo/src/utility_classes/utils---GeneralUtils/versions/-1/Original.ts
         *
         * /repo/src/utility_classes/utils---GeneralUtils/GeneralUtils.ts
         */
        if (!this.codeExtensionOf(filePath)) return;

        const dbRowTemp: IUtilityClasses = <any>tab.api.utilityClassObj;
        const folderPathForFolderName = dbRowTemp.folderPath.replace(/\//g, ' - ');
        const nameOfFilePathFromUI = `${folderPathForFolderName} -- ${dbRowTemp.name}`;

        const fileNameSegments = filePath.split('/');
        let apiName = '';
        let versionFromPath = '';

        if (filePath.includes(this.VERSIONS)) {
            versionFromPath = fileNameSegments[fileNameSegments.length - 2];
            if (versionFromPath === 'Original') versionFromPath = '-1';
            apiName = fileNameSegments[fileNameSegments.length - 4];
        } else {
            apiName = fileNameSegments[fileNameSegments.length - 2];
            versionFromPath = '-1';
        }

        if (isGitFolderOf(apiName, nameOfFilePathFromUI)) {
            for (const versionObj of tab.api.codeVersions) {
                if (versionObj.version === versionFromPath) versionObj.apiCodeStr = utf8Content;
            }
            if (tab.api.selectedVersion.version === versionFromPath) tab.editorCode.setValue(utf8Content);
        }
    }

    dataChangedInWebSocketEventValidationCode(filePath: string, tab: IAPIListTab, utf8Content: string) {
        /**
         * /repo/src/WebSocket events/Instance APIs -- mongodb -- test -- default -- Get all - gen/Instance APIs -- mongodb -- test -- default -- Get all - gen.yaml
         * /repo/src/WebSocket events/Instance APIs -- mongodb -- test -- default -- Get all - gen/versions/-1/Original.ts
         */
        if (tab.apiCategory.id === EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE) {
            if (!this.codeExtensionOf(filePath)) return;

            const fileNameSegments = filePath.split('/');
            let apiName = '';
            let versionFromPath = '';

            if (filePath.includes(this.VERSIONS)) {
                versionFromPath = fileNameSegments[fileNameSegments.length - 2];
                if (versionFromPath === 'Original') versionFromPath = '-1';
                apiName = fileNameSegments[fileNameSegments.length - 4];
            } else {
                apiName = fileNameSegments[fileNameSegments.length - 2];
                versionFromPath = '-1';
            }

            // The folder of a WebSocket event is its name with " -- " for "/".
            if (isGitFolderOf(apiName, (tab.api.name || '').replace(/\//g, ' -- '))) {
                for (const versionObj of tab.api.codeVersions) {
                    if (versionObj.version === versionFromPath) versionObj.apiCodeStr = utf8Content;
                }
                if (tab.api.selectedVersion.version === versionFromPath) tab.editorCode.setValue(utf8Content);
            }
        }
    }
}
