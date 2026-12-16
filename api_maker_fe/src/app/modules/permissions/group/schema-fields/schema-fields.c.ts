import { Component, OnDestroy, OnInit } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { debounceTime } from 'rxjs/operators';
import { ICollection } from 'src/app/interfaces/shared/db/ICollection';
import { IGroup } from 'src/app/interfaces/shared/models/IGroup';
import { ISchema } from 'src/app/interfaces/shared/models/ISchema';
import { InstanceS } from 'src/app/services/models/instance.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { IPrimeNGTreeBaseItem } from '../../../../interfaces/shared/plugins/primeng/IPrimeNGTreeBaseItem';

@Component({
    selector: 'app-w-schema-fields',
    templateUrl: './schema-fields.c.html',
})
export class SchemaFieldsC implements OnInit, OnDestroy {
    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    public propertiesListData: IPrimeNGTreeBaseItem[] = [];
    allTreeItemsMap: { [_id: string]: IPrimeNGTreeBaseItem } = {}; // it is checkedKeys map
    public selectedRows: IPrimeNGTreeBaseItem[] = [];
    public checkedKeysMap: { [key: string]: IPrimeNGTreeBaseItem } = {};
    public key = '_id';

    constructor(
        private instanceS: InstanceS,
        public eventCenterS: EventCenterS,
        public constantsS: ConstantsS,
        public generalS: GeneralCS,
    ) {
    }

    ngOnInit(): void {
        this.subscriptions.push(this.eventCenterS.collection.selectedCollections
            .pipe(debounceTime(300))
            .subscribe(async (collection: ICollection[]) => {
                await this.loadSchemas();
            }));
    }

    expandAll() {
        this.propertiesListData = this.generalS.setTreeExpansion(this.propertiesListData, true);
    }

    collapseAll() {
        this.propertiesListData = this.generalS.setTreeExpansion(this.propertiesListData, false);
    }

    async loadSchemas() {
        const collections: ICollection[] = this.eventCenterS.collection.selectedCollections.value;
        if (!collections.length) {
            await this.resetGridAndUrl();
            return;
        }

        this.loading.grid = true;
        const group: IGroup = this.eventCenterS.group.selectedGroups.value[0];
        await this.resetGridAndUrl();
        this.allTreeItemsMap = {};
        const schemas: ISchema[] = (await this.instanceS.getSchemas<ISchema[]>(collections).toPromise()).data;
        const newData: IPrimeNGTreeBaseItem[] = [];
        const schemaPropertyItems: IPrimeNGTreeBaseItem[][] = <any>[];
        for (const schema of schemas) {
            const primeNgPropertyItemsTemp = [];
            if (schema.propertyItems) {
                const primeNgItems: IPrimeNGTreeBaseItem[] = [];
                for (const propItem of schema.propertyItems) {
                    const primeNgItem = this.generalS.convertKTreeItemToPrimeNGTreeItem(propItem);
                    this.setReadWriteRecursively(group, primeNgItem);
                    primeNgItems.push(primeNgItem);
                    primeNgPropertyItemsTemp.push(primeNgItem);
                }
                schemaPropertyItems.push(primeNgItems); // it is converted to PrimeNG item.
            }

            const temp_id = schema.instanceName + ':' + schema.databaseName + ':' + schema.collectionName;
            const obj: Partial<IPrimeNGTreeBaseItem> = {
                label: `${schema.collectionName}`,
                children: primeNgPropertyItemsTemp,

                _id: temp_id,
                level1: true,
                instanceName: schema.instanceName,
                databaseName: schema.databaseName,
                collectionName: schema.collectionName,
            };
            newData.push(<any>obj);
            this.allTreeItemsMap[temp_id] = <any>obj;

            // Set parent for each item so we can set partial selection state in UI.
            for (const child of obj?.children || []) child.parent = obj;
        }
        this.propertiesListData = newData;

        // generate idMap
        for (const schemaPropertyItem of schemaPropertyItems) this.generateIdMap(schemaPropertyItem, this.allTreeItemsMap);

        // set data in url
        const properties = this.eventCenterS.group.fields.value.join(',');
        if (properties) {
            const tempIds: string[] = _.intersection(_.keys(this.allTreeItemsMap), this.eventCenterS.group.fields.value); // intersection to remove current checked which are no longer useful because of parent value check
            this.selectedRows = [];
            for (const id of tempIds) {
                if (this.allTreeItemsMap[id]) this.selectedRows.push(this.allTreeItemsMap[id]);
            }
            this.generalS.setDataInSelectedRowsFromIdArr(tempIds, this.selectedRows, this.allTreeItemsMap);
            this.setDataInEventCenter();
        }

        this.loading.grid = false;
    }

    setReadWriteRecursively(group: IGroup, propItem: IPrimeNGTreeBaseItem) {
        // Find in group fields and
        const obj = group?.fields?.[propItem.instanceName]?.[propItem.databaseName]?.[propItem.collectionName];
        if (!obj) return; // if collection doesn't found in group fields then no need to go recursively.
        const primeNGTreeBaseItem: IPrimeNGTreeBaseItem = <any>obj[propItem.path];
        if (primeNGTreeBaseItem) {
            propItem.allowRead = primeNGTreeBaseItem.allowRead;
            propItem.allowWrite = primeNGTreeBaseItem.allowWrite;
        } else propItem.allowRead = propItem.allowWrite = false;

        if (propItem.children && propItem.children.length) for (const item of propItem.children) this.setReadWriteRecursively(group, item);
    }

    private async resetGridAndUrl() {
        this.propertiesListData = [];
        this.allTreeItemsMap = {};
        this.selectedRows = [];
        this.checkedKeysMap = {};
        this.eventCenterS.group.schemaFields.next([]);
    }

    checkedChange() {
        this.setDataInEventCenter();
    }

    nodeSelected(event: any) {
        const node: IPrimeNGTreeBaseItem = event.node;
        node.allowRead = true;
    }

    nodeUnSelected(event: any) {
        const node: IPrimeNGTreeBaseItem = event.node;
        node.allowRead = false;
        node.allowWrite = false;
    }

    removeDataItemFromSelectedRows(dataItem: IPrimeNGTreeBaseItem) {
        if (!dataItem.allowRead && !dataItem.allowWrite) {
            const index = this.selectedRows.indexOf(dataItem);
            if (index >= 0) this.selectedRows.splice(index, 1);
        }
    }

    calculateCheckedKeysMap() {
        this.checkedKeysMap = {};
        for (const dataItem of this.selectedRows) this.checkedKeysMap[dataItem._id] = dataItem;
    }

    private setDataInEventCenter() {
        // this.selectedRows = _.uniq(this.selectedRows);
        this.calculateCheckedKeysMap();
        this.eventCenterS.group.fields.next(_.map(this.selectedRows, '_id'));

        const selectedFields: IPrimeNGTreeBaseItem[] = [];
        for (const dataItem of this.selectedRows) {
            if (this.allTreeItemsMap[dataItem._id]) selectedFields.push(dataItem);
        }
        this.eventCenterS.group.schemaFields.next(selectedFields);
    }

    generateIdMap(sourceData: IPrimeNGTreeBaseItem | IPrimeNGTreeBaseItem[], map: any) {
        if (Array.isArray(sourceData)) for (const sourceItem of sourceData) this.generateIdMap(sourceItem, map);
        else {
            map[sourceData._id] = sourceData;
            if (sourceData.children) this.generateIdMap(sourceData.children, map);
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
