import { Injectable } from '@angular/core';
import { ActivatedRoute, NavigationEnd, Router } from '@angular/router';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { EUserType } from '../../enums/shared/EUserType';
import { IUser } from '../../interfaces/shared/models/IUser';

@Injectable({ providedIn: 'root' })
export class NavigationS {
    currentPath;

    constructor(
        private authCS: AuthCS<IUser>,
        private router: Router,
        private route: ActivatedRoute,
    ) {
        router.events.subscribe((val) => {
            if (val instanceof NavigationEnd) this.currentPath = window.location.pathname;
        });
    }

    gotoDashboard() {
        if (this.authCS.gUser) {
            switch (this.authCS.gUser.userType) {
            case EUserType.ROOT: {
                this.router.navigate(['/dashboard/root']);
                break;
            }
            case EUserType.ADMIN: {
                this.router.navigate(['/dashboard/welcome']);
                break;
            }
            case EUserType.DEVELOPER: {
                this.router.navigate(['/dashboard/welcome']);
                break;
            }
            }
        }
    }

    getDashboardPath() {
        if (this.authCS.gUser) {
            switch (this.authCS.gUser.userType) {
            case EUserType.ROOT: {
                return '/dashboard/root';
            }
            case EUserType.ADMIN: {
                return '/dashboard/welcome';
            }
            case EUserType.DEVELOPER: {
                return '/dashboard/welcome';
            }
            }
        }
    }
}
