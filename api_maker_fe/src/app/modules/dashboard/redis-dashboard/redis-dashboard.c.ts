import { ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EFormAction } from '../../../../../common/app/enums/EFormAction';
import { EFormMode } from '../../../../../common/app/enums/EFormMode';
import { IEventData, IFormDataInstance } from '../../../../../common/app/enums/IFormDataInstance';
import { AuthCS } from '../../../../../common/app/services/auth-c.s';
import { GeneralCS } from '../../../../../common/app/services/general-c.s';
import { MonacoCS } from '../../../../../common/app/services/monaco-c.s';
import { NotificationCS } from '../../../../../common/app/services/notification-c.s';
import { ERequestMethod } from '../../../../assets/schema-types/types';
import { environment } from '../../../../environments/environment';
import { IUser } from '../../../interfaces/shared/models/IUser';
import { IPrimeNGTreeBaseItem } from '../../../interfaces/shared/plugins/primeng/IPrimeNGTreeBaseItem';
import { InstanceS } from '../../../services/models/instance.s';
import { ConstantsS } from '../../../services/utils/constants.s';
import { RedisNewKeyFormC } from './redis-new-key-form/redis-new-key-form.c';
import { editor } from '../../../../types/monaco/monaco';
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;

@Component({
    selector: 'app-redis-dashboard',
    templateUrl: './redis-dashboard.c.html',
    styleUrls: ['./redis-dashboard.c.scss'],
})
export class RedisDashboardC implements OnInit, OnDestroy {
    @Input('IsDependentOnGroup') isDependentOnGroup = true;

    public treeNodes: any[] = [];
    subscriptions: ISubscription[] = [];
    public selectedKeys: IPrimeNGTreeBaseItem[];
    public allTreeItemsMap: { [_id: string]: IPrimeNGTreeBaseItem } = {};
    editor: MonacoEditorProxy;
    editorOptionsSchema: IStandaloneEditorConstructionOptions = {
        readOnly: false,
        language: 'json',
        contextmenu: true,
    };

    loading = { grid: false };
    selectedItem: any;
    BE_HOST_PORT = environment.BE_HOST_PORT;

    @ViewChild('redisNewKeyFormC') redisNewKeyFormC: RedisNewKeyFormC;

    data: IFormDataInstance<any> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    public virtual: any = {
        itemHeight: 28,
    };

    public parsedData: any[];

    ttlValue;
    intervalRef;

    // </editor-fold>

    constructor(private monacoS: MonacoCS,
                public generalS: GeneralCS,
                private ns: NotificationCS,
                private authCS: AuthCS<IUser>,
                public constantsS: ConstantsS,
                public cd: ChangeDetectorRef,
                private confirmationService: ConfirmationService,
                private instanceS: InstanceS,
    ) {
    }

    ngOnInit(): void {
        this.getExternalRedisSetupFromPackageJson();
        this.loadRedisDataList();
        this.startTTLReduceInterval();

        this.subscriptions.push(this.data.eventChannel.subscribe((data: IEventData) => {
            if (!data) return;
            if (data.action === EFormAction.SAVED) {
                this.redisNewKeyFormC.hideModal();
                this.loadRedisDataList();
            } else if (data.action === EFormAction.UPDATED) {
                this.redisNewKeyFormC.hideModal();
                this.loadRedisDataList();
                this.ttlValue = data.data;
            }
        }));
        this.generalS.setNewTitle('Redis Dashboard');
    }

    /**
     * The name of a key in the tree : a long one (the hash of a cached answer) is cut in the middle, so the end which
     * tells two keys apart (`…_meta`) stays in sight. The whole name is its tooltip.
     */
    shortLabel(label: string): string {
        if (!label || label.length <= 24) return label;
        return `${label.slice(0, 8)}…${label.slice(-12)}`;
    }

    expandAll() {
        this.parsedData = this.generalS.setTreeExpansion(this.parsedData, true);
        this.cd.detectChanges();
    }

    collapseAll() {
        this.parsedData = this.generalS.setTreeExpansion(this.parsedData, false);
        this.cd.detectChanges();
    }

    async loadRedisDataList() {
        this.loading.grid = true;
        const treeNodesTemp = (await this.instanceS.getRedisKeysTree().toPromise()).data;
        for (const item of treeNodesTemp) this.generalS.convertKTreeItemToPrimeNGTreeItem(item);

        const allTreeItemsMapTemp = {};
        this.generalS.getMapOfAllItems(allTreeItemsMapTemp, treeNodesTemp);
        // this.generalS.setIsExpandedStateFromOldMap(this.allTreeItemsMap, allTreeItemsMapTemp, this.selectByKey);
        this.parsedData = treeNodesTemp;
        this.treeNodes = this.parsedData;
        this.allTreeItemsMap = allTreeItemsMapTemp;
        this.loading.grid = false;
        this.cd.detectChanges();
    }

    async selectedKeysChange() {
        this.ttlValue = '';
        if (this.selectedKeys.length === 1) {
            const selectedItem: IPrimeNGTreeBaseItem = this.selectedKeys[0];
            if (!selectedItem.children?.length) {
                const response = await this.instanceS.getRedisValue<any>(selectedItem.key).toPromise();
                if (response?.data?.value) {
                    if (typeof response?.data?.value === 'string') this.editor.setValue(<any>response.data.value);
                    else this.editor.setValue(JSON.stringify(response?.data?.value, null, 4));
                    if (response?.data?.ttl > 0) this.ttlValue = response.data.ttl;
                }
            } else {
                this.editor.setValue('');
            }
        } else this.editor.setValue('');
    }

    startTTLReduceInterval() {
        this.intervalRef = setInterval(() => {
            if (this.ttlValue > 0) this.ttlValue--;
        }, 1000);
    }

    stopTTLReduceInterval() {
        clearInterval(this.intervalRef);
    }

    async update() {
        try {
            this.loading.grid = true;
            const body = {
                keyName: this.selectedKeys[0].key,
                redisCodeStr: this.editor.getValue(),
                ttl: this.ttlValue,
            };
            await this.instanceS.updateRedisKeys<any>(body);
            this.data.mode = EFormMode.EDIT;
            this.ns.showSuccess(this.constantsS.redis.editSuccess);
            this.loading.grid = false;
        } catch (e) {
            this.loading.grid = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to update.');
        }
    }

    async updateTTL() {
        try {
            const body = {
                keyName: this.selectedKeys[0].key,
                redisCodeStr: this.editor.getValue(),
                ttl: this.ttlValue,
            };
            this.data.formData = undefined;
            this.data.mode = EFormMode.EDIT;
            this.data.eventChannel.emit({
                action: EFormAction.OPEN_FORM_IN_EDIT_MODE,
                data: body,
            });
            this.redisNewKeyFormC.showModal();
        } catch (e) {
            this.loading.grid = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to update TTL.');
        }
    }

    async editorGenerated(editor) {
        this.editor = editor;
        await this.monacoS.loadSchemaEditorSettings(this.BE_HOST_PORT, this.authCS.getUserId(), null);
    }

    add() {
        this.data.formData = undefined;
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.redisNewKeyFormC.showModal();
    }

    async keyDelete() {
        this.confirmationService.confirm({
            message: this.constantsS.redis.removePermanentConfirm(_.map(this.selectedKeys, 'key')),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        this.loading.grid = true;
        const res = await this.instanceS.redisKeyPermanentDelete<any>(_.map(this.selectedKeys, 'key')).toPromise();
        this.loading.grid = false;
        if (res.success) {
            this.ns.showSuccess(this.constantsS.redis.removePermanent);
            this.loadRedisDataList();
            this.editor.setValue('');
            this.selectedKeys = [];
            this.ttlValue = '';
        } else {
            this.ns.showErrorFromResponse(res, this.constantsS.redis.removePermanentError);
        }
    }

    isExternalRedisSetupDoneByRoot;

    async getExternalRedisSetupFromPackageJson() {
        this.loading.grid = true;
        try {
            const data = (await this.instanceS.getExternalSetupStatus().toPromise()).data;
            this.loading.grid = false;
            if (data.isRedisSetupDone === true) this.isExternalRedisSetupDoneByRoot = true;
            else this.isExternalRedisSetupDoneByRoot = false;
        } catch (e) {
            this.isExternalRedisSetupDoneByRoot = false;
        }
    }

    async flushAll() {
        this.confirmationService.confirm({
            message: this.constantsS.redis.flushAllConfirm,
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.flushAllData();
            },
        });
    }

    async flushAllData() {
        this.loading.grid = true;
        const res = await this.instanceS.resetCache().toPromise();
        this.loading.grid = false;
        if (res.success) {
            this.ns.showSuccess('Flush operation completed.');
            this.loadRedisDataList();
            this.selectedItem = false;
            this.editor.setValue('');
        } else {
            this.ns.showErrorFromResponse(res, this.constantsS.redis.removePermanentError);
        }
    }

    ngOnDestroy(): void {
        this.stopTTLReduceInterval();
        this.generalS.unsubscribe(this.subscriptions);
    }

    protected readonly ERequestMethod = ERequestMethod;
    protected readonly undefined = undefined;
}
