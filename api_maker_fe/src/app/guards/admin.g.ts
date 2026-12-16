import { Injectable } from '@angular/core';
import { ActivatedRouteSnapshot, Router, RouterStateSnapshot } from '@angular/router';
import { EUserType } from '../enums/shared/EUserType';
import { AuthCS } from '../../../common/app/services/auth-c.s';
import { IUser } from '../interfaces/shared/models/IUser';
import { UserS } from '../services/models/user.s';

@Injectable()
export class AdminG {
    constructor(
        private router: Router,
        private userS: UserS,
        private authCS: AuthCS<IUser>,
    ) {
    }

    canActivate(route: ActivatedRouteSnapshot, state: RouterStateSnapshot) {
        if (state.url === '/accounts/dev-accounts' && this.authCS.gUser && this.authCS.gUser.userType === EUserType.DEVELOPER) {
            this.router.navigate(['/dashboard/welcome']);
            return false;
        }

        if (this.authCS.gUser && (this.authCS.gUser.userType === EUserType.ADMIN || this.authCS.gUser.userType === EUserType.DEVELOPER)) {
            return true;
        }
        return false;
    }
}
