import { EGitStatus } from '../../../enums/shared/git/EGitStatus';
import { EGitSyncSubType } from '../../../enums/shared/git/EGitSyncSubType';
import { EGitSyncType } from '../../../enums/shared/git/EGitSyncType';

export interface IGitStatus {
    filePath?: string; // starting from /repo/src
    gitStatus?: EGitStatus;
    oldContent?: string;
    newContent?: string;
    monacoLanguage?: string;

    // other calculated fields
    filePathOriginal?: string; // starting from /src
    isRevertSupported?: boolean;

    gitSyncTypeMain?: EGitSyncType;
    gitSyncSub1?: EGitSyncSubType;
    gitSyncSub2?: EGitSyncSubType;
    gitSyncSub3?: EGitSyncSubType;

    // id related fields
    itemObjectIdMain?: string; // show revert button if this is present. // IAmEvent | ICustomApi
    itemObjectIdSub1?: string; // IAmEventListener | IApiVersion
    itemObjectIdSub2?: string; // IApiVersion | IApiHook
    itemObjectIdSub3?: string; // IApiHook

    configTSProperty?: any; // set old content in this property of object. // EGitSyncSubType.CONFIG_TS | DOCS_JSON
    revertPriority?: number; // Small means higher
}
