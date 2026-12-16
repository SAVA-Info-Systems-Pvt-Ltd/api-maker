import { Component, OnInit } from '@angular/core';
import { ActivatedRoute } from '@angular/router';

@Component({
    selector: 'app-fun-man-layout-tree',
    templateUrl: './fun-man-layout-tree.c.html',
})
export class FunManLayoutTreeC implements OnInit {
    constructor(
        public route: ActivatedRoute,
    ) {
    }

    ngOnInit(): void {
    }
}
