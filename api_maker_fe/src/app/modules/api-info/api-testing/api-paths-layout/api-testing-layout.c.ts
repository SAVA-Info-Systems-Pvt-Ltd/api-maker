import { Component, OnInit } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';

@Component({
    selector: 'app-api-testing-layout',
    templateUrl: './api-testing-layout.c.html',
})
export class ApiTestingLayoutC implements OnInit {
    constructor(public generalS: GeneralCS) {
    }

    ngOnInit(): void {
        // Default tab title for the API Testing page; overridden with the selected
        // API's name (AM - <apiName>) once an API is opened in a tab.
        this.generalS.setNewTitle('API Testing');
    }
}
