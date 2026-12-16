import { Component, Input, OnDestroy, OnInit } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { AuthCS } from '../../../../../common/app/services/auth-c.s';
import { IGeneralProps } from '../../../../assets/schema-types/InterfaceProps';
import { IDBMigration } from '../../../interfaces/shared/models/IDBMigration';
import { IUser } from '../../../interfaces/shared/models/IUser';
import { InstanceS } from '../../../services/models/instance.s';
import { UserS } from '../../../services/models/user.s';
import { GitS } from '../../../services/utils/git.s';

@Component({
    selector: 'app-git-pull-migration-script-model',
    templateUrl: './git-pull-migration-script-model.c.html',
})
export class GitPullMigrationScriptModelC implements OnInit, OnDestroy {
    @Input('showCheckbox') showCheckbox = true;
    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    rows: any[] = [];

    selectedGridRows: IDBMigration[] = [];
    gridKey = IGeneralProps._id;

    userData: IUser;
    @Input('modalId') modalId: string;

    constructor(private ns: NotificationCS,
                public gitS: GitS,
                public authCS: AuthCS<IUser>,
                private userS: UserS,
                public instanceS: InstanceS,
                public generalS: GeneralCS) {
    }

    ngOnInit(): void {

    }

    async init() {
        this.loading.grid = true;
        this.rows = [];
        this.selectedGridRows = [];
        this.loading.grid = false;
    }

    async showModal(remainDataMigrationScript) {
        $('#idGitPullMigrationScriptModel').modal('show');
        this.rows = remainDataMigrationScript;
    }

    hideModal() {
        $(`#idGitPullMigrationScriptModel`).modal('hide');
    }

    async clickExecuteDataMigrationScript() {
        this.loading.grid = true;
        this.userData = (await this.userS.getById<IUser>(this.authCS.gUser._id).toPromise()).data;
        try {
            const res = await this.instanceS.executeDataMigrationScript<any>(_.map(this.selectedGridRows, '_id'));
            if (res) {
                this.hideModal();
                this.ns.showSuccess('Database migration script executed successfully.');
                setTimeout(() => {
                    window.location.reload();
                }, 3000);
            }
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to execute database migration script.');
        }
        this.loading.grid = false;
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
