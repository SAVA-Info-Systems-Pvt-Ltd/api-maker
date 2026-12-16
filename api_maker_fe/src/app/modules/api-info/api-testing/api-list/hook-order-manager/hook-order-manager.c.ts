import { ChangeDetectionStrategy, ChangeDetectorRef, Component, EventEmitter, OnDestroy, OnInit, Output } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ISubscription } from 'rxjs-compat/Subscription';
import { IApiHook } from 'src/app/interfaces/shared/models/IApiVersion';
import { IAPIListTab } from 'src/app/interfaces/shared/pages/api-list/IAPIListTab';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { MoveS } from 'src/app/services/utils/move.s';
import { AuthCS } from '../../../../../../../common/app/services/auth-c.s';
import { IModelBaseProps } from '../../../../../../assets/schema-types/InterfaceProps';
import { EAPICategory } from '../../../../../enums/shared/EAPICategory';
import { ICollectionHooks } from '../../../../../interfaces/shared/models/ICollectionHooks';
import { IDatabaseHooks } from '../../../../../interfaces/shared/models/IDatabaseHooks';
import { IInstanceHooks, IInstanceHooks_P } from '../../../../../interfaces/shared/models/IInstanceHooks';
import { IUser } from '../../../../../interfaces/shared/models/IUser';
import { BaseServiceS } from '../../../../../services/models/base-service.s';
import { CollectionHooksS } from '../../../../../services/models/collection-hooks-s';
import { DatabaseHooksS } from '../../../../../services/models/database-hooks-s';
import { InstanceHooksS } from '../../../../../services/models/instance-hooks-s';

@Component({
    selector: 'app-hook-order-manager',
    templateUrl: './hook-order-manager.c.html',
    styleUrls: ['./hook-order-manager.c.scss'],
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class HookOrderManagerC implements OnInit, OnDestroy {
    loading = { grid: false };
    tab: IAPIListTab;
    existingHook: IInstanceHooks | IDatabaseHooks | ICollectionHooks;

    rowsPre: IApiHook[] = [];
    rowsMapPre: { [_id: string]: IApiHook } = {};
    selectedRowsPre: IApiHook[] = [];

    rowsPost: IApiHook[] = [];
    rowsMapPost: { [_id: string]: IApiHook } = {};
    selectedRowsPost: IApiHook[] = [];

    subscriptions: ISubscription[] = [];
    gridKey = IModelBaseProps._id;
    @Output() hookUpdated = new EventEmitter<any>();

    constructor(
        public generalS: GeneralCS,
        public constantsS: ConstantsS,
        public notificationCS: NotificationCS,
        public instanceHooksS: InstanceHooksS,
        public databaseHooksS: DatabaseHooksS,
        public collectionHooksS: CollectionHooksS,
        public authCS: AuthCS<IUser>,
        public moveS: MoveS,
        public cd: ChangeDetectorRef,
    ) {
    }

    ngOnInit(): void {
    }

    showModal(tab: IAPIListTab) {
        this.tab = tab;
        $(`#idHookOrderManager`).modal('show');
        this.loadGridData(tab).then();
    }

    hideModal() {
        this.tab = null;
        $(`#idHookOrderManager`).modal('hide');
    }

    async loadGridData(tab: IAPIListTab) {
        const baseService: BaseServiceS = this.getBaseService();
        this.existingHook = (await baseService.query({
            limit: 1,
            find: <IInstanceHooks_P>{
                _id: tab.api.id,
            },
        }).toPromise()).data?.[0];
        this.rowsPre = this.existingHook.preHooks || [];
        this.rowsPost = this.existingHook.postHooks || [];
        this.cd.detectChanges();
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }

    saveVersionCode(tab: IAPIListTab) {
        tab.saveVersionCode(tab, true);
    }

    async save() {
        try {
            const baseService: BaseServiceS = this.getBaseService();
            await baseService.put(this.existingHook._id, <ICollectionHooks>{
                preHooks: this.existingHook.preHooks,
                postHooks: this.existingHook.postHooks,
            }, { select: IModelBaseProps._id }).toPromise();
            this.notificationCS.showSuccess('Hooks saved successfully.');
            this.hideModal();
            this.hookUpdated.emit();
        } catch (e) {
            this.notificationCS.showErrorMessageFromErrorObject(e);
        }
    }

    getBaseService() {
        let baseService: BaseServiceS;
        if (this.tab.apiCategory.id === EAPICategory.INSTANCE_HOOKS) baseService = this.instanceHooksS;
        else if (this.tab.apiCategory.id === EAPICategory.DATABASE_HOOKS) baseService = this.databaseHooksS;
        else if (this.tab.apiCategory.id === EAPICategory.COLLECTION_HOOKS) baseService = this.collectionHooksS;
        return baseService;
    }
}
