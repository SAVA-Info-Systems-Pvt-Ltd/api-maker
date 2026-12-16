import { Injectable } from '@angular/core';
import { BehaviorSubject, Subject } from 'rxjs';
import { IDeployAPIMakerProgress, IGitPullProgress } from '../../assets/schema-types/types';
import { ELocalStorage } from '../enums/ELocalStorage';
import { IEventData } from '../enums/IFormDataInstance';
import { ECtrlPlusSCallFrom } from '../enums/shared/fe/ECtrlPlusSCallFrom';
import { IAmSystemLog } from '../interfaces/shared/models/IAmSystemLog';
import { IAmTestCase } from '../interfaces/shared/models/IAmTestCase';
import { ITestRunProgress } from '../interfaces/shared/test-run/ITestRun';
import { IIntervalArr } from '../interfaces/shared/models/IScheduler';
import { ISandboxDependency } from '../interfaces/shared/models/IUser';
import { IUtilityClasses } from '../interfaces/shared/models/IUtilityClasses';
import { ILocalClientPresence } from './local-clients';
import { IRefreshUtilityClass } from '../interfaces/shared/pages/utility-classes/IRefreshUtilityClass';

@Injectable({ providedIn: 'root' })
export class EventCenterCS {
    lastUtilityClassError: Error;

    headerC: any;

    header = {
        ctrlSCallbackFrom: <ECtrlPlusSCallFrom>ECtrlPlusSCallFrom.HEADER, // it should be any value of ECtrlPlusSCallFrom // ctrl+s
        ctrlSCallback: <Function>null,
    };

    utilityClasses = {
        name: '',
        isSaveButtonDisable: false,
        selectedUtilityClasses: new Subject<IUtilityClasses>(),
        detectChanges: new Subject<any>(),
        detectChangesForm: new Subject<any>(),
        refreshGrid: new Subject<IRefreshUtilityClass>(),
        removeRevertSave: new Subject<any>(),
        detectErrors: new Subject<IRefreshUtilityClass>(),
        updateUtility: new Subject<IUtilityClasses>(),
        revertUtilityRow: new Subject<IEventData>(),
        saveUtility: new Subject<any>(),
    };

    testCases = {
        selectedTestCases: new Subject<IAmTestCase>(),
        detectChanges: new Subject<any>(),
        detectChangesForm: new Subject<any>(),
        refreshGrid: new Subject<IRefreshUtilityClass[]>(),
    };

    userInfo = new Subject<IEventData>();
    localClientSyncToken = new Subject<IEventData>();
    mfaSettings = new Subject<IEventData>(); // "My Security" modal: authenticator app + recovery codes
    gUser = new Subject<IEventData>();

    sandboxDep = new Subject<ISandboxDependency>();
    intervalArr = new Subject<IIntervalArr>();
    systemLogs = new Subject<IAmSystemLog>();
    dataChangedInDatabase = new Subject<any>(); // We will receive event when data is changed in database by local client.
    /**
     * Live progress of a running API Maker deployment, pushed by every server taking part.
     * Events of runs the page did not start arrive here too : filter on `deployId`.
     */
    deployAPIMakerProgress = new Subject<IDeployAPIMakerProgress>();
    /**
     * Live progress of a running git pull. Every admin tab of the account receives these, not only the
     * one which started the pull : "pullId" says which run they belong to.
     */
    gitPullProgress = new Subject<IGitPullProgress>();
    /**
     * Live steps of a run of test cases. Every admin tab of the account receives them, for the runs of the browser
     * and for the ones of the local client (`npm run test`) : "runId" says which run they belong to.
     */
    testRunProgress = new Subject<ITestRunProgress>();
    /**
     * The local clients which sync the account (`BROWSER_LOCAL_CLIENTS`) : every developer who runs the local client with
     * its sync token. The server tells a tab when it registers, and again whenever one comes or goes. The bar shows them.
     */
    localClients = new BehaviorSubject<ILocalClientPresence[]>([]);
    /**
     * True while the Git page of *this* tab is driving a pull and showing its log.
     *
     * The websocket handler reloads the page as soon as a pull of this account succeeds, because every
     * `_id` in the database has just been replaced. That is right for every other tab and wrong for the
     * one watching the run : it would wipe the log at the exact moment it becomes worth reading. The
     * Git page takes ownership here and reads again what the pull replaced, without a reload (GitPullS).
     */
    gitPullOwnedByThisTab = false;

    constructor() {
        document.addEventListener('keydown', (e) => {
            // ctrl+s | cmd+s pressed
            if ((e.ctrlKey && e.key === 's') || (e.metaKey && e.key === 's')) {
                this.preventEventPropagation(e);
                if (this.header.ctrlSCallbackFrom && this.header.ctrlSCallback) this.header.ctrlSCallback();
            }

            // ctrl+t | cmd+t pressed
            if ((e.ctrlKey && e.key === 'b') || (e.metaKey && e.key === 'b')) {
                this.preventEventPropagation(e);
                const localValue = localStorage.getItem(ELocalStorage.NEW_TITLE);
                const newTitle = prompt('Provide new page title', localValue || '');
                if (newTitle) document.title = newTitle;
            }
        });
    }

    preventEventPropagation(e) {
        e.preventDefault();
        e.stopPropagation();
        e.stopImmediatePropagation();
    }
}
