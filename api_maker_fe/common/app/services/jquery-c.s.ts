import { Injectable, NgZone } from '@angular/core';
import { Router } from '@angular/router';

@Injectable({ providedIn: 'root' })
export class JqueryCS {
    constructor(
        private router: Router,
        private ngZone: NgZone,
    ) {
    }

    /**
     * all a tag click will pass through this function.
     */
    bindJqueryHooks() {
        // $(document).on('click', 'a', (event) => {
        //     this.ngZone.run(() => {
        //         let isFromNode = false;
        //         if (event && event.target && event.target.getAttribute('data-from-node')) isFromNode = true;
        //         if (event && event.target && isFromNode && event.target.pathname) {
        //             event.preventDefault();
        //             this.router.navigate([event.target.pathname]);
        //         }
        //     });
        // });
    }
}
