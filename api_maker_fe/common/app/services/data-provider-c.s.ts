import { Injectable } from '@angular/core';
import { EAmSystemLogType } from '../enums/shared/EAmSystemLogType';
import { EAPIBundleState } from '../enums/shared/EAPIBundleState';
import { EAPIId } from '../enums/shared/EAPIId';
import { EAPIVersionState } from '../enums/shared/EAPIVersionState';
import { IBaseDropdown } from '../interfaces/shared/IBaseDropdown';
import { IItemInterface } from '../interfaces/shared/IItemInterface';
import { EAPIBundleSubState } from '../enums/shared/EAPIBundleSubState';

@Injectable({
    providedIn: 'root',
})
export class DataProviderCS {
    constructor() {
    }

    /**
     * plaintext data languages are not supported by monaco editor.
     */
    getQuickTypeLanguages(): IItemInterface[] {
        return [
            {
                id: 'TypeScript',
                name: 'TypeScript',
                data: 'typescript',
            },
            {
                id: 'C#',
                name: 'C#',
                data: 'csharp',
            },
            {
                id: 'C++',
                name: 'C++',
                data: 'cpp',
            },
            {
                id: 'Crystal',
                name: 'Crystal',
                data: 'plaintext',
            },
            {
                id: 'Dart',
                name: 'Dart',
                data: 'dart',
            },
            {
                id: 'Elm',
                name: 'Elm',
                data: 'plaintext',
            },
            {
                id: 'Flow',
                name: 'Flow',
                data: 'plaintext',
            },
            {
                id: 'Go',
                name: 'Go',
                data: 'go',
            },
            {
                id: 'Haskell',
                name: 'Haskell',
                data: 'plaintext',
            },
            {
                id: 'Java',
                name: 'Java',
                data: 'java',
            },
            {
                id: 'JavaScript',
                name: 'JavaScript',
                data: 'javascript',
            },
            {
                id: 'JavaScript PropTypes',
                name: 'JavaScript PropTypes',
                data: 'javascript',
            },
            {
                id: 'JSON Schema',
                name: 'JSON Schema',
                data: 'json',
            },
            {
                id: 'Kotlin',
                name: 'Kotlin',
                data: 'kotlin',
            },
            {
                id: 'Objective-C',
                name: 'Objective-C',
                data: 'objective-c',
            },
            {
                id: 'Pike',
                name: 'Pike',
                data: 'plaintext',
            },
            {
                id: 'Python',
                name: 'Python',
                data: 'python',
            },
            {
                id: 'Ruby',
                name: 'Ruby',
                data: 'ruby',
            },
            {
                id: 'Rust',
                name: 'Rust',
                data: 'rust',
            },
            {
                id: 'Swift',
                name: 'Swift',
                data: 'swift',
            },
        ];
    }

    getApiBundleStates(): IItemInterface[] {
        return [
            {
                id: EAPIBundleState.DRAFT,
                name: 'Draft',
            },
            {
                id: EAPIBundleState.PENDING_APPROVAL,
                name: 'Pending Approval',
            },
            {
                id: EAPIBundleState.PUBLISHED,
                name: 'Published',
            },
            {
                id: EAPIBundleState.BLOCKED,
                name: 'Blocked',
            },
        ];
    }

    getApiBundleSubStates(): IItemInterface[] {
        return [
            {
                id: EAPIBundleSubState.PENDING_IMAGE_APPROVAL,
                name: 'Pending Image Approval',
            },
            {
                id: EAPIBundleSubState.IMAGE_APPROVED,
                name: 'Image Approval',
            },
        ];
    }

    getApiVersionStates(): IItemInterface[] {
        return [
            {
                id: EAPIVersionState.DRAFT,
                name: 'Draft',
            },
            {
                id: EAPIVersionState.PENDING_APPROVAL,
                name: 'Pending Approval',
            },
            {
                id: EAPIVersionState.PUBLISHED,
                name: 'Published',
            },
            {
                id: EAPIVersionState.DEPRECATED,
                name: 'Deprecated',
            },
            {
                id: EAPIVersionState.BLOCKED,
                name: 'Blocked',
            },
        ];
    }

    getSystemLogsDropdownForAM(): IBaseDropdown[] {
        return [
            {
                name: 'All Logs',
                value: 'ALL',
            },
            {
                name: 'Docker Logs',
                value: EAmSystemLogType.DOCKER_IMAGE_BUILD_LOGS,
            },
            {
                name: 'Git Pull Logs',
                value: EAmSystemLogType.GIT_PULL_HISTORY,
            },
        ];
    }
}
