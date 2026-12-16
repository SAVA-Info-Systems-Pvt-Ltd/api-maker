import { Injectable, NgModule } from '@angular/core';
import { Router, RouterModule, Routes } from '@angular/router';
import { AuthCS } from 'common/app/services/auth-c.s';
import { EUserType } from 'src/app/enums/shared/EUserType';
import { IUser } from 'src/app/interfaces/shared/models/IUser';
import { AppSharedM } from 'src/app/shared/app-shared.m';
import { DeploymentHooksFormC } from 'src/app/shared/c/deployment-hooks-form/deployment-hooks-form.c';
import { RecentHitsFromIpsModelC } from 'src/app/shared/c/deployment-hooks-form/hook-allowed-ip-model/recent-hits-from-ips-model.c';
import { CicdPageC } from './page-c/cicd-page.c';

/** CI/CD Integration is for admins : a developer and the root user go to the welcome page. */
@Injectable()
export class CicdAdminG {
    constructor(private router: Router, private authCS: AuthCS<IUser>) {
    }

    canActivate() {
        if (this.authCS.gUser?.userType === EUserType.ADMIN) return true;
        this.router.navigate(['/dashboard/welcome']);
        return false;
    }
}

/**
 * CI/CD Integration, at `/utility/cicd` : the deployment hooks of this project. Loaded only when a person opens it, the
 * dialog of a hook with it (the dialog of an allowed address is the shared one : the engine webhooks use it too).
 */
const routes: Routes = [
    { path: '', component: CicdPageC, canActivate: [CicdAdminG] },
];

@NgModule({
    imports: [RouterModule.forChild(routes), AppSharedM],
    declarations: [CicdPageC, DeploymentHooksFormC, RecentHitsFromIpsModelC],
    providers: [CicdAdminG],
})
export class CicdM {
}
