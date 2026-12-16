import { Component, OnInit } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';

@Component({
    selector: 'app-dash-dev',
    templateUrl: './dash-dev.c.html',
})
export class DashDevC implements OnInit {
    constructor(public generalS: GeneralCS) {
    }

    ngOnInit(): void {
        this.generalS.setNewTitle('Dashboard');
    }
}
