import { ChangeDetectorRef, Component, Input, OnDestroy, OnInit, ViewChild, ViewEncapsulation } from '@angular/core';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { GeneralCS } from 'common/app/services/general-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { debounceTime } from 'rxjs/operators';
import { ICollection } from 'src/app/interfaces/shared/db/ICollection';
import { ISupportedAPI } from 'src/app/interfaces/shared/pages/api-list/ISupportedAPI';
import { IGroupByData } from 'src/app/interfaces/shared/pages/groups/IGroupByData';
import { InstanceS } from 'src/app/services/models/instance.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { HookViewerDialogC } from 'src/app/shared/c/hook-viewer-dialog/hook-viewer-dialog.c';
import { IModelBaseProps, ISupportedAPIProps } from '../../../../../assets/schema-types/InterfaceProps';
import { ERequestMethod } from '../../../../../assets/schema-types/types';
import { EAPIId } from '../../../../enums/shared/EAPIId';
import { ILogApiLevelSettings, ILogProfile } from '../../../../interfaces/shared/models/ILogProfile';
import { IPrimeNGTreeBaseItem } from '../../../../interfaces/shared/plugins/primeng/IPrimeNGTreeBaseItem';
import { DbCellCommonS } from '../../../api-info/db-cell/services/db-cell-common-s.service';

@Component({
    selector: 'app-w-supported-api',
    templateUrl: './supported-api.c.html',
    encapsulation: ViewEncapsulation.None,
    styles: [`
    `],
})
export class SupportedApiC implements OnInit, OnDestroy {
    @Input('isLPM') isLPM = false;
    @Input('isDependentOnGroup') isDependentOnGroup = false;
    @Input('isFilterLogTable') isFilterLogTable = false;
    @Input('treeViewId') treeViewId = '';
    @Input() groupFilter?: string;

    @ViewChild('hookViewerDialogC') hookViewerDialogC: HookViewerDialogC;

    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    public supportedApiGroups: IGroupByData[] = [];
    public supportedApiArr: ISupportedAPI[] = <any>[];
    public allTreeItemsMap: { [_id: string]: IGroupByData } = {};
    ERequestMethod = ERequestMethod;
    EAPIId = EAPIId;
    public selectedRows: IGroupByData[] = [];
    public key = '_id';

    constructor(
        private instanceS: InstanceS,
        public eventCenterS: EventCenterS,
        public constantsS: ConstantsS,
        private dbCellCommonS: DbCellCommonS,
        public generalS: GeneralCS,
        public cd: ChangeDetectorRef,
        private notificationS: NotificationCS,
    ) {
    }

    ngOnInit(): void {
        this.subscriptions.push(this.eventCenterS.collection.selectedCollections
            .pipe(debounceTime(300))
            .subscribe(async (collection: ICollection[]) => {
                await this.loadSupportedAPIs();
            }));
    }

    async loadSupportedAPIs() {
        const collections: ICollection[] = this.eventCenterS.collection.selectedCollections.value;
        if (!collections.length) {
            await this.resetGridAndUrl();
            return;
        }

        this.loading.grid = true;
        if (!this.isLPM && !this.isDependentOnGroup) await this.resetGridAndUrl();
        this.supportedApiArr = (await this.instanceS.instanceAPIList<ISupportedAPI[]>(collections, undefined)).data;
        this.allTreeItemsMap = <any>_.keyBy(this.supportedApiArr, IModelBaseProps._id);

        const groupByCollectionId = _.groupBy(this.supportedApiArr, ISupportedAPIProps.collectionId);
        const groups: IGroupByData[] = [];
        for (const key in groupByCollectionId) {
            groups.push(<any><Partial<IGroupByData>>{
                field: ISupportedAPIProps.collectionId,
                value: key,
                children: <any>groupByCollectionId[key],
            });
        }

        for (const group of groups) {
            const api: ISupportedAPI = <any>group.children[0];
            const groupId = api.instanceName + ':' + api.databaseName + ':' + api.collectionName;

            group.name = group.value;
            group._id = groupId;
            group.level1 = true;
            group.isGroup = true;
            group.instanceName = api.instanceName;
            group.category = api.category;
            group.instanceName = api.instanceName;
            group.databaseName = api.databaseName;
            group.collectionName = api.collectionName;
            group.children = <any>group.children;
            if (this.isLPM) {
                for (const item of <IPrimeNGTreeBaseItem[]>group.children || []) {
                    item.level2 = true;
                }
            }
            this.allTreeItemsMap[group._id] = group;

            // Set parent for each item so we can set partial selection state in UI.
            for (const child of group?.children || []) child.parent = group;
        }

        for (const item of groups) this.generalS.convertKTreeItemToPrimeNGTreeItem(<any>item);

        if (this.isLPM) {
            if (this.eventCenterS.group.selectedGroups.value[0]?.queryParams?.supportedApiNames?.length) {
                const logProfile: ILogProfile = <any>this.eventCenterS.group.selectedGroups.value[0];
                for (const eventName of logProfile?.queryParams?.supportedApiNames) {
                    if (this.allTreeItemsMap[eventName]) {
                        this.allTreeItemsMap[eventName].saveResponseInLog = (<ILogApiLevelSettings>logProfile.supportedApiLog?.[eventName])?.saveResponseInLog || false;
                    }
                }
            }
        }

        // for group
        if (this.eventCenterS.group.supportedApiIds.value.length && this.isDependentOnGroup) {
            const newSelectionArray = _.intersection(_.keys(this.allTreeItemsMap), this.eventCenterS.group.supportedApiIds.value); // intersection to remove current checked which are no longer useful because of parent value check
            this.generalS.setDataInSelectedRowsFromIdArr(newSelectionArray, this.selectedRows, this.allTreeItemsMap);
            this.eventCenterS.group.supportedApiIds.next(newSelectionArray);
        }

        // for log filter
        if (this.eventCenterS.filterInLog.supportedApiIds.value.length && this.isFilterLogTable) {
            const newSelectionArray = _.intersection(_.keys(this.allTreeItemsMap), this.eventCenterS.filterInLog.supportedApiIds.value); // intersection to remove current checked which are no longer useful because of parent value check
            this.generalS.setDataInSelectedRowsFromIdArr(newSelectionArray, this.selectedRows, this.allTreeItemsMap);
            this.eventCenterS.filterInLog.supportedApiIds.next(newSelectionArray);
            if (this.isFilterLogTable) this.dbCellCommonS.extractNameAndSetForLogTable(newSelectionArray, this.allTreeItemsMap, 'supportedApiNames', 'id');
        }

        this.setDataInEventCenter();
        this.supportedApiGroups = groups;
        this.loading.grid = false;
        this.cd.detectChanges();

        const collection = collections[0];
        await this.instanceS.setHooksCountInCollectionApisArr(
            collection.instanceName, collection.databaseName, collection.name,
            this.supportedApiArr, this.groupFilter,
        );
        this.cd.detectChanges();
    }

    async openHookViewer(event: Event, api: ISupportedAPI, hookType: 'pre' | 'post') {
        event.stopPropagation();
        const collection = this.eventCenterS.collection.selectedCollections.value[0];
        if (!collection) return;
        try {
            const hooks = await this.instanceS.getCollectionApiHooksDetail(collection.instanceName, collection.databaseName, collection.name, api.id, hookType);
            this.hookViewerDialogC.showModal({
                title: `${api.nameForApiListUI || api.name} — ${hookType === 'pre' ? 'Pre' : 'Post'} Hooks`,
                hookType,
                hooks,
                groupFilter: this.groupFilter,
                saveFn: async (updatedHooks, changed) => {
                    await this.instanceS.saveCollectionApiHooks(collection.instanceName, collection.databaseName, collection.name, api.id, hookType, updatedHooks);
                    if (changed) this.notificationS.showSuccess('API hooks saved.');
                    await this.instanceS.setHooksCountInCollectionApisArr(collection.instanceName, collection.databaseName, collection.name, this.supportedApiArr, this.groupFilter);
                    this.cd.detectChanges();
                },
            });
        } catch (e) {
            this.notificationS.showError('Unable to load hook details.');
        }
    }

    private async resetGridAndUrl() {
        this.supportedApiGroups = [];
        this.supportedApiArr = <any>[];
        this.allTreeItemsMap = {};
        this.eventCenterS.group.supportedAPIs.next([]);
        this.eventCenterS.filterInLog.supportedAPIs.next([]);
    }

    expandAll() {
        this.supportedApiGroups = this.generalS.setTreeExpansion(this.supportedApiGroups, true);
        this.cd.detectChanges();
    }

    collapseAll() {
        this.supportedApiGroups = this.generalS.setTreeExpansion(this.supportedApiGroups, false);
        this.cd.detectChanges();
    }

    checkedChange() {
        setTimeout(async () => {
            for (const key in this.allTreeItemsMap) {
                const value = this.allTreeItemsMap[key];
                if (this.selectedRows.indexOf(<any>value) === -1) value.saveResponseInLog = false;
            }
            this.setDataInEventCenter();
            this.cd.detectChanges();
        }, 100);
    }

    private setDataInEventCenter() {
        const selectedAPIs = this.selectedRows;
        if (this.isDependentOnGroup) {
            this.eventCenterS.group.supportedAPIs.next(<any>selectedAPIs);
            this.eventCenterS.group.selectedSupportedAPIs.next(selectedAPIs);
        }
        if (this.isFilterLogTable) this.eventCenterS.filterInLog.supportedAPIs.next(<any>selectedAPIs);

        if (this.isDependentOnGroup) this.eventCenterS.group.supportedApiIds.next(_.map(this.selectedRows, '_id'));
        if (this.isFilterLogTable) {
            this.eventCenterS.filterInLog.supportedApiIds.next(_.map(this.selectedRows, '_id'));
            this.dbCellCommonS.extractNameAndSetForLogTable(_.map(this.selectedRows, '_id'), this.allTreeItemsMap, 'supportedApiNames', 'id');
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
