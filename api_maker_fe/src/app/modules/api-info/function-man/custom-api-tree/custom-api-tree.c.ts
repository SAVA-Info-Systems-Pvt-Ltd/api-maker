import { HttpClient } from '@angular/common/http';
import { ChangeDetectorRef, Component, EventEmitter, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { Router } from '@angular/router';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { EQueryParam } from 'common/app/enums/EQueryParam';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { ELocalStorage } from 'common/app/enums/ELocalStorage';
import { EViewMode } from 'common/app/enums/EViewMode';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EAPICategory } from 'src/app/enums/shared/EAPICategory';
import { ICustomApi } from 'src/app/interfaces/shared/models/ICustomApi';
import { FunctionS } from 'src/app/services/models/function.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { CloneApiModalC } from '../../../../../../common/app/components/clone-api-modal/clone-api-modal.c';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { ERequestMethod } from '../../../../../assets/schema-types/types';
import { environment } from '../../../../../environments/environment';
import { EModelApiPaths } from '../../../../enums/shared/EAPIId';
import { EUserType } from '../../../../enums/shared/EUserType';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { IPrimeNGTreeBaseItem } from '../../../../interfaces/shared/plugins/primeng/IPrimeNGTreeBaseItem';
import { FunManFormC } from '../fun-man-form/fun-man-form.c';

@Component({
    selector: 'app-custom-api-tree',
    templateUrl: './custom-api-tree.c.html',
})
export class CustomApiTreeC implements OnInit, OnDestroy {
    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<ICustomApi> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    gridKey = IModelBaseProps._id;

    EUserType = EUserType;
    BE_HOST_PORT: string = environment.BE_HOST_PORT;
    EAPICategory = EAPICategory;
    EQueryParam = EQueryParam;

    leafSelected: boolean = false;
    public selectedRows: IPrimeNGTreeBaseItem[] = undefined;
    public treeNodes: IPrimeNGTreeBaseItem[] = [];
    public allTreeItemsMap: { [_id: string]: IPrimeNGTreeBaseItem } = {};
    public apiCount: number = 0; // total number of custom APIs (leaf nodes) in the tree.

    @ViewChild('funManFormC') FunManFormC: FunManFormC;
    @ViewChild('cloneApiModalC') cloneApiModalC: CloneApiModalC;

    constructor(
        private functionS: FunctionS,
        public generalS: GeneralCS,
        private notificationS: NotificationCS,
        private navigationCS: NavigationCS,
        public authCS: AuthCS<IUser>,
        public constantsS: ConstantsS,
        public eventCenterS: EventCenterS,
        public cd: ChangeDetectorRef,
        public router: Router,
        public http: HttpClient,
        private confirmationService: ConfirmationService,
    ) {
    }

    ngOnInit(): void {
        this.loadTreeData();
        this.subscriptions.push(this.data.eventChannel.subscribe((data: IEventData) => {
            this.FunManFormC.hideModal();
            this.loadTreeData();
        }));
        this.generalS.setNewTitle('Custom APIs');
    }

    async navigateToGridView() {
        this.generalS.setViewMode(ELocalStorage.VIEW_MODE_CUSTOM_API, EViewMode.TABLE);
        await this.router.navigate(['api-info', 'custom-api', 'functions']);
    }

    expandAll() {
        this.treeNodes = this.generalS.setTreeExpansion(this.treeNodes, true);
        this.cd.detectChanges();
    }

    collapseAll() {
        this.treeNodes = this.generalS.setTreeExpansion(this.treeNodes, false);
        this.cd.detectChanges();
    }

    async loadTreeData() {
        const treeNodesTemp = (await this.functionS.getCustomAPITree().toPromise()).data;
        for (const item of treeNodesTemp) this.generalS.convertKTreeItemToPrimeNGTreeItem(item);
        const allTreeItemsMapTemp = {};
        this.generalS.getMapOfAllItems(allTreeItemsMapTemp, treeNodesTemp);

        for (const nodeKey of Object.keys(allTreeItemsMapTemp)) {
            const oldObj: IPrimeNGTreeBaseItem = this.allTreeItemsMap[nodeKey];
            if (oldObj) {
                const value: IPrimeNGTreeBaseItem = allTreeItemsMapTemp[nodeKey];
                value.expanded = oldObj.expanded;
            }
        }

        this.treeNodes = treeNodesTemp;
        this.allTreeItemsMap = allTreeItemsMapTemp;
        this.apiCount = this.setApiCounts(this.treeNodes);

        this.loading.grid = false;
        this.cd.detectChanges();
    }

    /**
     * Stamps every folder node with the number of APIs (leaves) beneath it, and their names (the speed and traffic of a
     * folder add up the ones of its APIs), and returns the total.
     */
    private setApiCounts(nodes: IPrimeNGTreeBaseItem[], names: string[] = []): number {
        let total = 0;
        for (const node of nodes || []) {
            if (node.children?.length) {
                node.apiNames = [];
                node.apiCount = this.setApiCounts(node.children, node.apiNames);
                names.push(...node.apiNames);
                total += node.apiCount;
            } else {
                if (node.data?.name) names.push(node.data.name);
                total++;
            }
        }
        return total;
    }

    add() {
        this.data.formData = undefined;
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.FunManFormC.showModal();
    }

    edit() {
        if (!this.leafSelected) return;
        this.data.formData = this.selectedRows[0].data;
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.FunManFormC.showModal();
    }

    getSelectedLeafRows(): IPrimeNGTreeBaseItem[] {
        return (this.selectedRows || []).filter((node) => !node.children?.length);
    }

    isNodeSelected(node: IPrimeNGTreeBaseItem): boolean {
        return !!this.selectedRows?.includes(node);
    }

    removePermanentDialog() {
        const leafRows = this.getSelectedLeafRows();
        if (leafRows.length > 1) {
            this.removePermanentBulkDialog();
            return;
        }
        if (!this.leafSelected) return;
        this.confirmationService.confirm({
            message: this.constantsS.functions.removePermanentConfirm(this.selectedRows[0]?.data?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        if (!this.getSelectedRowId()) return;
        this.loading.grid = true;
        try {
            const guidPlusUser = `${this.getSelectedRowGuid()}:${this.authCS.gUser._id}`;
            const res = await this.functionS.permanentDelete<ICustomApi>(guidPlusUser).toPromise();
            if (res.success) {
                this.notificationS.showSuccess(this.constantsS.functions.removePermanent);
                this.resetGridAndUrl(); // make it 0 because currently selected row might not available.
                await this.loadTreeData();
                this.leafSelected = false;
            } else {
                this.notificationS.showErrorFromResponse(res, this.constantsS.functions.removePermanentError);
            }
        } catch (e) {
            this.notificationS.showError(this.constantsS.functions.removePermanentError);
        }
        this.loading.grid = false;
    }

    removePermanentBulkDialog() {
        const leafRows = this.getSelectedLeafRows();
        if (leafRows.length < 2) return;
        this.confirmationService.confirm({
            message: this.constantsS.functions.removePermanentBulkConfirm(leafRows.length),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanentBulk();
            },
        });
    }

    async removePermanentBulk() {
        const leafRows = this.getSelectedLeafRows();
        if (leafRows.length < 2) return;
        this.loading.grid = true;
        try {
            const results = await Promise.all(leafRows.map((row) => {
                const guidPlusUser = `${row.data?.guid}:${this.authCS.gUser._id}`;
                return this.functionS.permanentDelete<ICustomApi>(guidPlusUser).toPromise();
            }));
            const failedCount = results.filter((res) => !res.success).length;
            if (failedCount === 0) {
                this.notificationS.showSuccess(this.constantsS.functions.removePermanentBulk(leafRows.length));
            } else if (failedCount < leafRows.length) {
                this.notificationS.showError(`${leafRows.length - failedCount} of ${leafRows.length} custom APIs removed. ${failedCount} failed.`);
            } else {
                this.notificationS.showError(this.constantsS.functions.removePermanentBulkError);
            }
            this.resetGridAndUrl(); // make it 0 because currently selected row might not available.
            await this.loadTreeData();
            this.leafSelected = false;
        } catch (e) {
            this.notificationS.showError(this.constantsS.functions.removePermanentBulkError);
        }
        this.loading.grid = false;
    }

    async resetDependents() {
        await this.navigationCS.setQueryParam(EQueryParam.custom_api, null);
    }

    async functionSelected() {
        this.resetDependents();
        this.fillData();
        if (this.getSelectedRowId()) this.generalS.setNewTitle((<ICustomApi>this.selectedRows[0].data).name, EAPICategory.CUSTOM_APIS);
        else this.generalS.setNewTitle('Custom APIs');
        if (this.getSelectedRowId() && !this.selectedRows[0].children?.length) this.leafSelected = true;
        else this.leafSelected = false;
    }

    private resetGridAndUrl() {
        this.selectedRows = undefined;
    }

    async fillData() {
        if (!this.selectedRows) {
            await this.navigationCS.setQueryParam(EQueryParam.custom_api, '');
            return;
        }
        const id = this.getSelectedRowId();
        if (id) { // get instances from apis and set in query param
            await this.navigationCS.setQueryParam(EQueryParam.custom_api, id);
        } else this.resetDependents();
    }

    getSelectedRowId() {
        return this.selectedRows?.[0]?.data?._id;
    }

    getSelectedRowGuid() {
        return this.selectedRows?.[0]?.data?.guid;
    }

    // async redirectToApiTestingPage(event, testApi: ICustomApi) {
    //     event.stopPropagation();
    //     await this.router.navigate(['/api-info/api-testing/testing'], {
    //         queryParams: {
    //             [EQueryParam.at_category]: EAPICategory.CUSTOM_APIS,
    //             [EQueryParam.at_user]: this.authCS.getUserId(),
    //             [EQueryParam.at_api]: testApi._id,
    //         },
    //     });
    // }

    dblClickCustomAPIsGrid() {
        setTimeout(() => {
            this.edit();
        }, 10);
    }

    async clone() {
        await this.cloneApiModalC.showModal(this.getSelectedRowId(), null, async (success: boolean) => {
            if (success) {
                await this.loadTreeData();
            }
            this.cd.detectChanges();
        });
    }

    async copyValue(event: MouseEvent, value: string) {
        event.stopPropagation();
        if (!value) return;
        const ok = await this.generalS.copyToClipboard(value);
        if (ok) this.notificationS.showSuccess(`Copied "${value}" to clipboard.`);
        else this.notificationS.showError('Unable to copy to clipboard.');
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }

    protected readonly ERequestMethod = ERequestMethod;
    protected readonly EModelApiPaths = EModelApiPaths;
}
