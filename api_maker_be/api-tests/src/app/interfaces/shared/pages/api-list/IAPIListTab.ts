import { EContentType } from '../../../../../assets/schema-types/types';
import { ICollection } from '../../db/ICollection';
import { IDatabase } from '../../db/IDatabase';
import { IBaseDropdown } from '../../IBaseDropdown';
import { IItemInterface } from '../../IItemInterface';
import { IAmEvent } from '../../models/IAmEvent';
import { IInstance } from '../../models/IInstance';
import { ISupportedAPI } from './ISupportedAPI';
import { IPostmanCGLanguageListRes } from '../../postman-cg/IPostmanCGLanguageListRes';
import { MonacoEditorProxy } from '../../MonacoEditorProxy';

export interface IAPIListTab {
    id?: number;
    isHavingSchemaAPI?: boolean;
    response?: string; // API response test
    responseContentType?: EContentType;
    log?: string; // log string of API
    editorResponse?: MonacoEditorProxy;
    editorLogs?: MonacoEditorProxy;
    editorBody?: MonacoEditorProxy;
    editorCode?: MonacoEditorProxy;
    // events?: EventEmitter<ETabEvents>; // it was not used anywhere so commented for now.
    axiosResponse?: any;

    allInstances?: IInstance[];
    allDatabases?: IDatabase[];
    allCollections?: ICollection[];
    allEvents?: IAmEvent[];

    apiList?: ISupportedAPI[];
    // apiListGroupedData?: GroupResult[]; // filtered data of apiList
    // supportedAPILIst?: ISupportedAPI[];

    apiCategory?: IItemInterface;
    instance?: IInstance;
    database?: IDatabase;
    collection?: ICollection;
    amEvent?: IAmEvent;
    api?: ISupportedAPI; // selected item of dropdown
    hookType?: IItemInterface;

    duration?: string;
    /** The time of the last request, in milliseconds : `duration` as a number. */
    durationMS?: number;
    sendButtonText?: string;

    // hook related variables
    hookFormData?: any; // IFormDataInstance<IApiHook>; // can not actually import it is used in backend
    testHook?: boolean;

    projectType?: string;
    apiVersionId?: string;
    hooksVersion?: any;
    eventVersion?: any;
    schedulerVersion?: any;
    docsFrameId?: string;

    // child functions
    saveVersionCode?: Function;
    loadDbMigrationScripts?: Function;
    loadProcessInitializerScripts?: Function;
    loadTokenGenerators?: Function;
    loadSchedulers?: Function;
    loadCustomAPIs?: Function;
    loadInstanceHooks?: Function;
    loadDatabaseHooks?: Function;
    loadCollectionHooks?: Function;

    monacoDecorations?: any;
    insDbColHookType?: 'pre' | 'post';
    integrationLang?: IPostmanCGLanguageListRes;
}

export enum ETabEvents {
    TAB_SELECTED_PRE_HOOK = 'TAB_SELECTED_PRE_HOOK',
    TAB_SELECTED_POST_HOOK = 'TAB_SELECTED_POST_HOOK',
    HOOK_SAVED = 'HOOK_SAVED',
    API_CHANGED = 'API_CHANGED',
    HOOK_UPDATED = 'HOOK_UPDATED',
    HOOK_DELETED = 'HOOK_DELETED',
    HOOK_OPEN_FORM_IN_ADD_MODE = 'OPEN_FORM_IN_ADD_MODE',
    HOOK_OPEN_FORM_IN_VIEW_MODE = 'OPEN_FORM_IN_VIEW_MODE',
    HOOK_OPEN_FORM_IN_EDIT_MODE = 'OPEN_FORM_IN_EDIT_MODE',
}

export interface IApiTabEvent {
    type: ETabEvents;
    tab: IAPIListTab;

    data?: any;
}
