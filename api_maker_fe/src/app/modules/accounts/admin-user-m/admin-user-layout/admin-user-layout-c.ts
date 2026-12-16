import { Component, OnInit } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';

@Component({
    selector: 'app-admin-user-layout',
    templateUrl: './admin-user-layout-c.html',
})
export class AdminUserLayoutC implements OnInit {
    constructor(public generalS: GeneralCS) {
    }

    ngOnInit(): void {
        this.generalS.setNewTitle('Admin Users');
    }
}
