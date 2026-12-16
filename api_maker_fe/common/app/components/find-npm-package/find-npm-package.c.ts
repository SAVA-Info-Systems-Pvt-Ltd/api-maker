import { ChangeDetectionStrategy, ChangeDetectorRef, Component, Input, OnDestroy, OnInit } from '@angular/core';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { IModelBaseProps } from '../../../assets/schema-types/InterfaceProps';
import { IEventData, IFormDataInstance } from '../../enums/IFormDataInstance';
import { INpmResponse } from '../../interfaces/shared/utils/npm/INpmResponse';
import { FEStoreCS } from '../../services/fe-store-c.s';
import { GeneralCS } from '../../services/general-c.s';
import { NotificationCS } from '../../services/notification-c.s';
import { SandboxSettingsPkgVersionsModalC } from '../sandbox-settings-pkg-versions-modal/sandbox-settings-pkg-versions-modal.c';

@Component({
    selector: 'find-npm-package',
    templateUrl: './find-npm-package.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class FindNpmPackageC implements OnInit, OnDestroy {
    @Input() data: IFormDataInstance<INpmResponse>;
    @Input('modalId') modalId: string;
    @Input('hostAndPort') hostAndPort: string;
    @Input() pkgVersionModal: SandboxSettingsPkgVersionsModalC;

    loading = { grid: false };
    EFormMode = EFormMode;
    subscriptions: ISubscription[] = [];

    searchText = '';
    gridKey = IModelBaseProps._id;
    selectedRows: INpmResponse[] = [];
    rows: INpmResponse[] = [];
    rowsMap: { [_id: string]: INpmResponse } = {};

    constructor(
        public feStoreCS: FEStoreCS,
        public generalS: GeneralCS,
        public notificationCS: NotificationCS,
        public cd: ChangeDetectorRef) {
    }

    ngOnInit(): void {
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) this.resetState();
            this.cd.detectChanges();
        }));
    }

    showModal() {
        $(`#${this.modalId}`).modal('show');
    }

    hideModal() {
        $(`#${this.modalId}`).modal('hide');
    }

    resetState() {
        this.rows = [];
        this.rowsMap = {};
        this.searchText = '';
        this.selectedRows = [];
    }

    /** The package chosen : its versions to pick one from. */
    async save() {
        const selected: INpmResponse = this.selectedRows[0];
        if (selected && this.pkgVersionModal) await this.pkgVersionModal.showPkgVersions(selected.name);
    }

    findLibraries() {
        this.loading.grid = true;
        this.cd.detectChanges();

        setTimeout(async () => {
            try {
                this.selectedRows = [];
                const resp: any = await this.feStoreCS.npmSearch(this.hostAndPort, this.searchText);
                if (resp.success) {
                    this.rows = resp.data;
                    this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
                } else this.notificationCS.showError(resp.message);
            } catch (e) {
            }
            this.loading.grid = false;
            this.cd.detectChanges();
        });
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
