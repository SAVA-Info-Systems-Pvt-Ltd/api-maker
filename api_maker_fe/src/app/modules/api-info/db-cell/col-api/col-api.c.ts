import { Component, EventEmitter, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { Router } from '@angular/router';
import { EFormMode } from 'common/app/enums/EFormMode';
import { EQueryParam } from 'common/app/enums/EQueryParam';
import { IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { ICollection } from 'src/app/interfaces/shared/db/ICollection';
import { ISupportedAPI } from 'src/app/interfaces/shared/pages/api-list/ISupportedAPI';
import { FunctionS } from 'src/app/services/models/function.s';
import { HookViewerDialogC } from 'src/app/shared/c/hook-viewer-dialog/hook-viewer-dialog.c';
import { InstanceS } from 'src/app/services/models/instance.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { EAPICategory } from '../../../../enums/shared/EAPICategory';
import { EUserType } from '../../../../enums/shared/EUserType';
import { IUser } from '../../../../interfaces/shared/models/IUser';

@Component({
    selector: 'app-col-api-w',
    templateUrl: './col-api.c.html',
    styles: [`
    `],
})
export class ColApiC implements OnInit, OnDestroy {
    @Input('showCheckbox') showCheckbox = true;
    @Input('showHooksCount') showHooksCount = false;
    @Input() groupFilter?: string;

    @ViewChild('hookViewerDialogC') hookViewerDialogC: HookViewerDialogC;

    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<ISupportedAPI> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    rows: ISupportedAPI[] = [];
    /** The collection the rows belong to : the log button of a row needs to know whose API it is. */
    logCollection: ICollection;
    readonly EAPICategory = EAPICategory;
    rowsMap: { [_id: string]: ISupportedAPI } = {};
    showAll: boolean = false;
    selectedRows: ISupportedAPI[] = [];
    gridKey = IModelBaseProps._id;
    EUserType = EUserType;

    constructor(
        private instanceS: InstanceS,
        private generalS: GeneralCS,
        private navigationCS: NavigationCS,
        private notificationCS: NotificationCS,
        public authCS: AuthCS<IUser>,
        public constantsS: ConstantsS,
        public eventCenterS: EventCenterS,
        public router: Router,
    ) {
    }

    ngOnInit(): void {
        this.subscriptions.push(this.eventCenterS.collection.selectedCollections.subscribe(async (collections: ICollection[]) => {
            if (!collections[0]) return this.resetGridAndUrl();
            else await this.loadGridData(collections[0]);
        }));
    }

    async loadGridData(collection: ICollection) {
        this.loading.grid = true;
        try {
            await this.resetGridAndUrl();
            this.selectedRows = [];
            this.rows = ((await this.instanceS.instanceAPIList<ISupportedAPI[]>([collection], undefined)).data || []);
            this.logCollection = collection;
            this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);

            if (this.showHooksCount) await this.instanceS.setHooksCountInCollectionApisArr(collection.instanceName, collection.databaseName, collection.name, this.rows, this.groupFilter);

            const collectionApiParam: string = this.navigationCS.getQueryParam(EQueryParam.collection_api);
            const api = this.rowsMap[collectionApiParam];
            if (api) {
                this.selectedRows = [api];
                this.eventCenterS.colApi.selectedApi.next(api);
            }
            this.loading.grid = false;
        } catch (e) {
            console.log(e);
            this.loading.grid = false;
        }
    }

    async resetDependents() {
        this.eventCenterS.colApi.selectedApi.next(undefined);
        await this.navigationCS.setQueryParam(EQueryParam.collection_api, null);
    }

    async apiSelected() {
        await this.resetDependents();
        // this.selectedRows = this.generalS.getSelectedRowIds(event, this.gridKey);
        await this.fillData();
    }

    private async resetGridAndUrl() {
        this.rows = [];
        this.selectedRows = [];
        this.rowsMap = {};
        this.eventCenterS.colApi.selectedApi.next(undefined);
        // await this.navigationCS.setQueryParam(EQueryParam.collection_api, null); // we will not set that, it creates issue on page refresh, previous component will reset in reset dependents.
    }

    async fillData() {
        if (!this.selectedRows.length) {
            await this.navigationCS.setQueryParam(EQueryParam.collection_api, null);
            this.eventCenterS.colApi.selectedApi.next(null);
            return;
        }
        const api = this.selectedRows[0];
        if (api) {
            this.eventCenterS.colApi.selectedApi.next(api);
            await this.navigationCS.setQueryParam(EQueryParam.collection_api, api._id);
        }
    }

    /* async redirectToApiTestingPage(event, testApi: ISupportedAPI) {
        event.stopPropagation();
        const instanceId = this.eventCenterS.instance.selectedInstances.value[0]._id;
        const collection = this.eventCenterS.collection.selectedCollections.value[0];
        const db = this.eventCenterS.database.selectedDatabases.value[0];
        await this.router.navigate(['/api-info/api-testing/testing'], {
            queryParams: {
                [EQueryParam.at_category]: EAPICategory.INSTANCES,
                [EQueryParam.at_instance]: instanceId,
                [EQueryParam.at_user]: this.authCS.getUserId(),
                [EQueryParam.at_database]: db._id,
                [EQueryParam.at_collection]: collection._id,
                [EQueryParam.at_api]: testApi._id,
            },
        });
    } */

    async openHookViewer(api: ISupportedAPI, hookType: 'pre' | 'post') {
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
                    if (changed) this.notificationCS.showSuccess('API hooks saved.');
                    if (this.showHooksCount) await this.instanceS.setHooksCountInCollectionApisArr(collection.instanceName, collection.databaseName, collection.name, this.rows, this.groupFilter);
                },
            });
        } catch (e) {
            this.notificationCS.showError('Unable to load hook details.');
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
