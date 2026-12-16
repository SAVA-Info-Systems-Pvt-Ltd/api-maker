import { Injectable } from '@angular/core';
import { ActivatedRouteSnapshot, RouterStateSnapshot } from '@angular/router';
import { NavigationS } from '../services/utils/navigation.s';
import { AuthCS } from '../../../common/app/services/auth-c.s';
import { IUser } from '../interfaces/shared/models/IUser';

@Injectable()
export class LoginG {
    constructor(
        private navigationS: NavigationS,
        private authCS: AuthCS<IUser>,
    ) {
    }

    canActivate(route: ActivatedRouteSnapshot, state: RouterStateSnapshot) {
        if (!this.authCS.gUser) {
            return true;
        } else {
            this.navigationS.gotoDashboard();
        }
    }
}
