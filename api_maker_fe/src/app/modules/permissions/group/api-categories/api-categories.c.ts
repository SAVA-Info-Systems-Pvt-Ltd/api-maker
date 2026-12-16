import { ChangeDetectionStrategy, ChangeDetectorRef, Component, Input, OnDestroy, OnInit } from '@angular/core';
import { EQueryParam } from 'common/app/enums/EQueryParam';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EAPICategory, EAPICategoryNames } from 'src/app/enums/shared/EAPICategory';
import { IItemInterface } from 'src/app/interfaces/shared/IItemInterface';
import { IGroup } from 'src/app/interfaces/shared/models/IGroup';
import { DataProviderS } from 'src/app/services/data-provider.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { IGeneralProps } from '../../../../../assets/schema-types/InterfaceProps';

@Component({
    selector: 'app-w-api-categories',
    templateUrl: './api-categories.c.html',
    styles: [`
    `],
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ApiCategoriesC implements OnInit, OnDestroy {
    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    rows: IItemInterface[];
    rowsMap: { [_id: string]: IItemInterface } = {};

    selectedRows: IItemInterface[] = [];
    gridKey = 'id';
    @Input('isFilterLogTable') isFilterLogTable = false;
    @Input() typeIsGroup: string;

    constructor(
        private generalS: GeneralCS,
        private notificationS: NotificationCS,
        private navigationCS: NavigationCS,
        private authCS: AuthCS<IUser>,
        public constantsS: ConstantsS,
        public eventCenterS: EventCenterS,
        private dataProviderS: DataProviderS,
        private cd: ChangeDetectorRef,
    ) {
    }

    ngOnInit(): void {
        const arr = this.dataProviderS.getApiCategoriesForWebSocketAndGroup();
        if (this.typeIsGroup === 'GROUP') this.rows = arr.filter((item) => item.id !== EAPICategory.SCHEDULERS && item.id !== EAPICategory.EVENTS);
        else if (this.typeIsGroup === 'LOG_PROFILE') this.rows = arr;
        this.init();
    }

    async init() {
        this.rowsMap = _.keyBy(this.rows, IGeneralProps.id);
        this.eventCenterS.apiCategory.selectedApiCategory.next([]);

        const urlParamId = this.navigationCS.getQueryParam(EQueryParam.api_category);
        if (this.rowsMap[urlParamId]) {
            this.eventCenterS.apiCategory.selectedApiCategory.next([this.rowsMap[urlParamId]]);
            this.selectedRows.length = 0;
            this.selectedRows.push(this.rowsMap[urlParamId]);
            await this.fillData();
        }

        this.subscriptions.push(this.eventCenterS.group.selectedGroups.subscribe(async (groups: IGroup[]) => {
            if (!groups.length) return;
            this.commonGetQueryParam();
        }));

        if (this.isFilterLogTable) {
            this.commonGetQueryParam();
        }

        this.loading.grid = false;
    }

    commonGetQueryParam() {
        const currentApiCategoryParam = this.navigationCS.getQueryParam(EQueryParam.api_category);
        if (!currentApiCategoryParam) {
            setTimeout(() => { // it is not able to set if not given in timeout.
                this.navigationCS.setQueryParam(EQueryParam.api_category, EAPICategory.INSTANCES);
            }, 0);
            this.eventCenterS.apiCategory.selectedApiCategory.next([this.rows[0]]);
            this.selectedRows = [];
            this.selectedRows.push(this.rows[0]);
        }
        this.cd.markForCheck();
    }

    async resetDependents() {
        this.eventCenterS.apiCategory.selectedApiCategory.next([]);
        await this.navigationCS.setQueryParam(EQueryParam.api_category, null);
    }

    async apiCategorySelected() {
        this.resetDependents();
        // this.selectedRows = this.generalS.getSelectedRowIds(event, this.gridKey);
        this.fillData();
    }

    async fillData() {
        if (!this.selectedRows.length) {
            this.resetDependents();
            return;
        }

        const apiCategory = this.selectedRows[0];
        if (apiCategory) {
            this.eventCenterS.apiCategory.selectedApiCategory.next(this.selectedRows);
            await this.navigationCS.setQueryParam(EQueryParam.api_category, apiCategory.id);
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
