import { ChangeDetectorRef, Component, OnDestroy, OnInit } from '@angular/core';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EAPICategory } from 'src/app/enums/shared/EAPICategory';
import { IGroup } from 'src/app/interfaces/shared/models/IGroup';
import { ILogProfile } from 'src/app/interfaces/shared/models/ILogProfile';
import { EventCenterS } from 'src/app/services/utils/event-center.s';

@Component({
    selector: 'app-group-layout',
    templateUrl: './group-layout.c.html',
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

        .w-groups { width: 22rem; }
        .w-categories { width: 17rem; }
        .w-ins-db { width: 30rem; }
        .w-collection { width: 33rem; }
        .w-ins-apis { width: 35rem; }
        .w-col-apis { width: 35rem; }
        .w-schema-fields { width: 35rem; }

        /* What the groups (22rem), the categories (17rem), the two gaps and the padding of the page leave : no sideways scroll */
        .w-custom-apis { width: calc(100vw - 22rem - 17rem - 16px - 1rem); }
        .w-system-apis { width: calc(100vw - 22rem - 17rem - 16px - 1rem); }
        .w-web-sockets { width: calc(100vw - 22rem - 17rem - 16px - 1rem); }

    `],
})
export class GroupLayoutC implements OnInit, OnDestroy {
    EAPICategory = EAPICategory;
    selectedGroupName: string | null = null;
    private subscriptions: ISubscription[] = [];

    constructor(
        public eventCenterS: EventCenterS,
        private cd: ChangeDetectorRef,
    ) {
    }

    ngOnInit(): void {
        this.subscriptions.push(
            this.eventCenterS.group.selectedGroups.subscribe((groups: (IGroup & ILogProfile)[]) => {
                this.selectedGroupName = groups?.length ? groups[0].name : null;
                this.cd.detectChanges();
            }),
        );
    }

    ngOnDestroy(): void {
        this.eventCenterS.group.apisRegex = <any>{};
        for (const s of this.subscriptions) s.unsubscribe();
    }
}
