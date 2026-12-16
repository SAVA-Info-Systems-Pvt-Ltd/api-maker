import { Component, OnInit } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';

@Component({
    selector: 'app-dash-root',
    templateUrl: './dash-root.c.html',
})
export class DashRootC implements OnInit {
    constructor(public generalS: GeneralCS) {
    }

    ngOnInit(): void {
        this.generalS.setNewTitle('Dashboard');
    }
}
