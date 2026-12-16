import { Injectable } from '@angular/core';
import { ActivatedRouteSnapshot, RouterStateSnapshot } from '@angular/router';
import { EUserType } from '../enums/shared/EUserType';
import { AuthCS } from '../../../common/app/services/auth-c.s';
import { IUser } from '../interfaces/shared/models/IUser';

@Injectable()
export class AdminOrDevOrRootG {
    constructor(
        private authCS: AuthCS<IUser>,
    ) {
    }

    canActivate(route: ActivatedRouteSnapshot, state: RouterStateSnapshot) {
        if (this.authCS.gUser && (
            this.authCS.gUser.userType === EUserType.ADMIN
            || this.authCS.gUser.userType === EUserType.DEVELOPER
            || this.authCS.gUser.userType === EUserType.ROOT)
        ) {
            return true;
        }
        return false;
    }
}
