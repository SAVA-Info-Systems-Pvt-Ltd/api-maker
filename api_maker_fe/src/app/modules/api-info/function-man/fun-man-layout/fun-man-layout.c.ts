import { Component, OnInit } from '@angular/core';
import { ActivatedRoute } from '@angular/router';

@Component({
    selector: 'app-fun-man-layout',
    templateUrl: './fun-man-layout.c.html',
})
export class FunManLayoutC implements OnInit {
    mode: 'tree' | 'grid' = 'tree';

    constructor(
        public route: ActivatedRoute,
    ) {
    }

    ngOnInit(): void {
        this.route.queryParams.subscribe((queryParams) => {
            if (queryParams.mode) this.mode = queryParams.mode;
        });
    }
}
