import { Component, OnInit, ViewChild } from '@angular/core';
import { EFormMode } from 'common/app/enums/EFormMode';
import { AuthCS } from 'common/app/services/auth-c.s';
import { ConstantsCS } from 'common/app/services/constants-c.s';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ConfirmationService } from 'primeng/api';
import { environment } from 'src/environments/environment';
import { IDeploymentHooks } from '../../../../interfaces/shared/models/IDeploymentHooks';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { DeploymentHooksS } from '../../../../services/models/deployment-hooks-s';
import { UserS } from '../../../../services/models/user.s';
import { DeploymentHooksFormC } from '../../../../shared/c/deployment-hooks-form/deployment-hooks-form.c';
import { GitInsightsS, IGitRepo } from '../../git/services/git-insights.s';
import { callersText, errorText, hookAddress } from '../cicd-logic';

/**
 * The page CI/CD Integration : the deployment hooks of this project. A Git host calls a hook on a push, or another CI
 * calls it when it is done. Each hook pulls the repository of this project : the one its Git settings name. There is
 * one repository : the page shows it, and the branch a call pulls when it names none.
 */
@Component({
    selector: 'app-cicd-page',
    templateUrl: './cicd-page.c.html',
    styleUrls: ['./cicd-page.c.scss'],
    providers: [GitInsightsS],
})
export class CicdPageC implements OnInit {
    @ViewChild('hookForm') hookForm!: DeploymentHooksFormC;

    hooks: IDeploymentHooks[] = [];
    loading = false;
    loadError = '';
    /** A repository is set in the Git settings of the account. */
    hasRepository = false;
    /** The repository, without its credentials : null when its address is no web address. */
    repo: IGitRepo | null = null;
    /** The branch a call pulls when it names none : the working branch of the account. */
    branch = '';
    readonly docsUrl = 'https://docs.apimaker.dev/v4/docs/Git/git.html#deployment-hooks';

    constructor(
        private deploymentHooksS: DeploymentHooksS,
        private userS: UserS,
        private authCS: AuthCS<IUser>,
        private insightsS: GitInsightsS,
        private generalCS: GeneralCS,
        private notificationCS: NotificationCS,
        private confirmationService: ConfirmationService,
        private constantsCS: ConstantsCS,
    ) {
    }

    ngOnInit() {
        this.generalCS.setNewTitle('CI/CD Integration');
        this.load();
    }

    /** The hooks and the repository they pull, read together. */
    async load() {
        this.loading = true;
        this.loadError = '';
        try {
            const [hooks, user] = await Promise.all([
                this.deploymentHooksS.query({ find: { user: this.authCS.getUserId() } }).toPromise(),
                // The users API is the one answer which carries the Git URL in a form the browser can read.
                this.userS.getById<IUser>(this.authCS.getUserId(), { gitBranch: 1 }).toPromise(),
            ]);
            this.hooks = (<any>hooks)?.data || [];
            const account = (<any>user)?.data || {};
            this.hasRepository = !!account.gitUrlWithCredentials;
            this.repo = this.insightsS.getRepo(account.gitUrlWithCredentials);
            this.branch = account.gitBranch || '';
        } catch (e) {
            this.loadError = errorText(e?.error || e, 'The deployment hooks could not be read.');
        } finally {
            this.loading = false;
        }
    }

    /** Who may call a hook, in words. */
    callers(hook: IDeploymentHooks): string {
        return callersText(hook);
    }

    /** The address of a hook : its secret and its branch left to fill in. */
    address(hook: IDeploymentHooks): string {
        return hookAddress(environment.BE_HOST_PORT, this.authCS.getUserPath(), hook.hookUrl, hook.hookAccessToken, true, 'DEPLOY_FROM_BRANCH');
    }

    async copy(hook: IDeploymentHooks) {
        if (await this.generalCS.copyToClipboard(this.address(hook))) this.notificationCS.showSuccess('Address copied. Put the secret of the hook in place of YOUR_SECRET_VALUE, or give it to your Git host in its own field.');
        else this.notificationCS.showWarning('The browser did not allow the copy.');
    }

    add() {
        this.hookForm.showModal(<any>{}, EFormMode.ADD, async (success: boolean) => {
            if (success) await this.load();
        });
    }

    edit(hook: IDeploymentHooks) {
        this.hookForm.showModal(hook, EFormMode.EDIT, async (success: boolean) => {
            if (success) await this.load();
        });
    }

    remove(hook: IDeploymentHooks) {
        this.confirmationService.confirm({
            message: this.constantsCS.deploymentHooks.removePermanentConfirm,
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                try {
                    const res = await this.deploymentHooksS.permanentDelete<IDeploymentHooks>(hook._id).toPromise();
                    if (!res?.success) {
                        this.notificationCS.showErrorFromResponse(res, this.constantsCS.deploymentHooks.removePermanentError);
                        return;
                    }
                    this.notificationCS.showSuccess(this.constantsCS.deploymentHooks.removePermanent);
                    await this.load();
                } catch (e) {
                    this.notificationCS.showErrorFromResponse(e?.error || e, this.constantsCS.deploymentHooks.removePermanentError);
                }
            },
        });
    }

    trackHook(_: number, hook: IDeploymentHooks) {
        return hook._id;
    }
}
