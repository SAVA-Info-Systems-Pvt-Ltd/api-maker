import { Injectable } from '@angular/core';
import { Router } from '@angular/router';
import { EUserType } from '../enums/shared/EUserType';
import { AuthCS } from '../../../common/app/services/auth-c.s';
import { IUser } from '../interfaces/shared/models/IUser';

/** The pages of the root user and of admins : the Database Installer. A developer goes home. */
@Injectable()
export class AdminOrRootG {
    constructor(private router: Router, private authCS: AuthCS<IUser>) {
    }

    canActivate() {
        const type = this.authCS.gUser?.userType;
        if (type === EUserType.ADMIN || type === EUserType.ROOT) return true;
        if (type === EUserType.DEVELOPER) this.router.navigate(['/dashboard/welcome']);
        return false;
    }
}
