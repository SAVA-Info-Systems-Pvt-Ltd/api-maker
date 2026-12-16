import { Component, OnDestroy, OnInit } from '@angular/core';
import { EAPICategory } from 'src/app/enums/shared/EAPICategory';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { EInstanceApiWidgetMode } from '../../../../enums/pages/api-settings/EInstanceApiWidgetMode';
import { InstanceS } from '../../../../services/models/instance.s';
import { ConstantsS } from '../../../../services/utils/constants.s';

@Component({
    selector: 'app-logProfile-layout',
    templateUrl: './logProfile-layout.c.html',
    styles: [`
        .vertical-height-instances { height: 248px; }
        .vertical-height-db { height: calc(100vh - 306px); }
        .vertical-height-max { height: calc(100vh - 52px); }

        .v-div {
            display: inline-block;
            height: calc(100vh - 52px);
            float: left;
        }
        .v-div + .v-div { margin-left: 8px; }

        .w-profiles { width: 25rem; }
        .w-categories { width: 17rem; }
        .w-ins-db { width: 25rem; }
        .w-collection { width: 28rem; }
        .w-ins-apis { width: 45rem; }

        /* What the profiles (25rem), the categories (17rem), the two gaps and the padding of the page leave : no sideways scroll */
        .w-custom-apis { width: calc(100vw - 25rem - 17rem - 16px - 1rem); }
        .w-system-apis { width: calc(100vw - 25rem - 17rem - 16px - 1rem); }
        .w-web-sockets { width: calc(100vw - 25rem - 17rem - 16px - 1rem); }
        .w-events { width: calc(100vw - 25rem - 17rem - 16px - 1rem); }
        .w-schedulers { width: calc(100vw - 25rem - 17rem - 16px - 1rem); }

    `],
})
export class LogProfileLayoutC implements OnInit, OnDestroy {
    isExternalLogsSetupDoneByRoot;
    loading: boolean;
    EAPICategory = EAPICategory;

    constructor(
        public eventCenterS: EventCenterS,
        private instanceS: InstanceS,
        public constantsS: ConstantsS,
    ) {
    }

    ngOnInit(): void {
        // The "All …" notes of the shared widgets say what this profile logs, not what it permits
        this.constantsS.group.allNotesVerb = 'Logged';
        this.getExternalRedisSetupFromPackageJson();
    }

    async getExternalRedisSetupFromPackageJson() {
        this.loading = true;
        try {
            const data = (await this.instanceS.getExternalSetupStatus().toPromise()).data;
            this.loading = false;
            if (data.isLogsSetupDone === true) {
                this.isExternalLogsSetupDoneByRoot = true;
            } else this.isExternalLogsSetupDoneByRoot = false;
        } catch (e) {
            this.isExternalLogsSetupDoneByRoot = false;
        }
    }

    ngOnDestroy(): void {
        this.constantsS.group.allNotesVerb = 'Permitted';
        this.eventCenterS.group.apisRegex = <any>{};
    }

    protected readonly EInstanceApiWidgetMode = EInstanceApiWidgetMode;
}
