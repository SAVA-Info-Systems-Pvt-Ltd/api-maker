import { Injectable } from '@angular/core';
import { confirmDelete, confirmMessage, cmAction, cmStrong, CM_NO_UNDO } from '../utils/confirm-message';

@Injectable({
    providedIn: 'root',
})
export class ConstantsCS {
    DATE_FORMAT_USER: string = 'DD-MM-YYYY';
    DATETIME_FORMAT_USER: string = 'DD-MM-YYYY hh:mm A';
    DATETIME_FORMAT_USER_WITH_SECONDS: string = 'DD-MM-YYYY hh:mm:ss A';

    sandbox = {
        install: 'Package installed successfully.',
        uninstall: 'Package uninstalled successfully.',
    };

    version = {
        addSuccess: 'Version added successfully.',
        editSuccess: 'Version edited successfully.',
        removePermanentConfirm: (name?: string) => confirmDelete('code version', name),
        removeSoft: 'Version removed.',
        removeError: 'Version removal operation failed.',
        removePermanent: 'Version permanently removed.',
        removePermanentError: 'Permanently Version removal operation failed.',
    };

    user = {
        removePermanentConfirm: (name?: string) => confirmDelete('admin user', name),
        removePermanent: 'Admin User permanently removed.',
        removePermanentError: 'Permanently admin user removal operation failed.',
        addSuccess: 'Admin user added successfully.',
        editSuccess: 'Admin user edited successfully.',
    };

    /** The developer users of an admin (page Dev Account) : the same messages, in the words of that page. */
    devUser = {
        removePermanentConfirm: (name?: string) => confirmDelete('developer user', name),
        removePermanent: 'Developer user permanently removed.',
        removePermanentError: 'Permanently developer user removal operation failed.',
        addSuccess: 'Developer user added successfully.',
        editSuccess: 'Developer user edited successfully.',
    };

    deploymentHooks = {
        removePermanentConfirm: confirmDelete('deployment hook', null, ['Calls to its URL no longer start a deployment.']),
        removePermanent: 'Deployment Hooks permanently removed.',
        removePermanentError: 'Permanently deployment hooks removal operation failed.',
        addSuccess: 'Deployment Hooks added successfully.',
        editSuccess: 'Deployment Hooks edited successfully.',
    };

    engineHooks = {
        removePermanentConfirm: (name?: string) => confirmDelete('engine webhook', name, ['Calls to its address no longer upgrade or downgrade the engine.']),
        removePermanent: 'Engine webhook removed.',
        removePermanentError: 'The engine webhook could not be removed.',
        addSuccess: 'Engine webhook added.',
        editSuccess: 'Engine webhook saved.',
    };

    server = {
        removePermanentConfirm: (name?: string) => confirmDelete('server', name),
    };

    utilityClassesS = {
        removePermanentConfirm: (name?: string) => confirmDelete('utility class', name),
        removePermanent: 'Utility Classes permanently removed.',
        removePermanentError: 'Permanently Utility Classes removal operation failed.',
        addSuccess: 'Utility Classes added successfully.',
        editSuccess: 'Utility Classes edited successfully.',
    };

    secret = {
        removePermanentConfirm: (name?: string) => confirmDelete('secret', name),
        removePermanent: 'Secret permanently removed.',
        removePermanentError: 'Permanently secret removal operation failed.',
        addSuccess: 'Secret added successfully.',
        editSuccess: 'Secret edited successfully.',
    };

    apiBundle = {
        removePermanentConfirm: (name?: string) => confirmDelete('API bundle', name),
        removePermanent: 'API bundle permanently removed.',
        removeSoft: 'API bundle removed.',
        removeError: 'API bundle removal operation failed.',
        addSuccess: 'API bundle added successfully.',
        editSuccess: 'API bundle edited successfully.',
    };

    testCases = {
        removePermanentConfirm: (name?: string) => confirmDelete('test case', name),
        removePermanent: 'Test Case permanently removed.',
        removePermanentError: 'Permanently Test Case removal operation failed.',
        addSuccess: 'Test Case added successfully.',
        editSuccess: 'Test Case edited successfully.',
        mockExist: 'This Mock method already exist.',
        unsavedChanges: confirmMessage({
            tone: 'warning',
            question: `${cmAction('Leave')} this test case? Its unsaved changes will be lost.`,
        }),
        clearRunConfirm: confirmMessage({
            tone: 'warning',
            question: `${cmAction('Clear')} the results and the coverage of the last run?`,
            details: ['The test cases show as not run until the next run, in this tab and after a reload.'],
        }),
        clearCoverageConfirm: confirmMessage({
            tone: 'warning',
            question: `${cmAction('Clear')} the coverage of the last run?`,
            details: ['Its results stay. Run the test cases with the coverage on to collect it again.'],
        }),
        clearRunSuccess: 'The results and the coverage of the last run are cleared.',
        clearCoverageSuccess: 'The coverage of the last run is cleared.',
        clearError: 'Unable to clear the last run.',
    };

    systemLogs = {
        removePermanentConfirm: confirmDelete('log'),
        removeAllPermanentConfirm: confirmMessage({
            tone: 'danger',
            question: `${cmAction('Delete')} ${cmStrong('all the logs')} shown in this list?`,
            warning: CM_NO_UNDO,
        }),
        removePermanent: 'Docker logs permanently removed.',
        removePermanentError: 'Permanently docker logs removal operation failed.',
    };

    constructor() {
    }
}
