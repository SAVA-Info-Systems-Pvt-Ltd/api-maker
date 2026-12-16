import { EComponentNames } from '../../../enums/shared/fe/EComponentNames';

export interface IEditorTypesLoadRequest {
    storeApiVersionId?: string;

    /** System will load types of these custom APIs */
    enableSeparateSandboxForThis?: string;

    allowAllPackagesOfAdmin?: boolean;
}

export enum EDocsEventType {
    TEXT_SELECTED = 'TEXT_SELECTED',
    TEXT_COPIED = 'TEXT_COPIED',
    INSERT_CODE = 'INSERT_CODE',
}

export interface IDocsEventData {
    type: EDocsEventType;
    selectedText: string;
    docsHostPort: string;
    hideHeaderFooter?: boolean;
    componentName?: EComponentNames;
}
