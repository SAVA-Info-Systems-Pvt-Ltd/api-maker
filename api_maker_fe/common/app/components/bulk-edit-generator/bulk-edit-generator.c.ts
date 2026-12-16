import { Component, OnDestroy, OnInit } from '@angular/core';
import { FormBuilder } from '@angular/forms';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EHeader, ESupportedAPIParamType, ISupportedAPIParam } from '../../../assets/schema-types/types';
import { IOrderByProps } from '../../../assets/schema-types/InterfaceProps';
import { editor } from '../../../../src/types/monaco/monaco';
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { MonacoEditorProxy } from '../../interfaces/shared/MonacoEditorProxy';

@Component({
    selector: 'app-w-bulk-edit-generator',
    templateUrl: './bulk-edit-generator.c.html',
})
export class BulkEditGeneratorC implements OnInit, OnDestroy {
    subscriptions: ISubscription[] = [];
    cb: Function;
    editorAnalysis: MonacoEditorProxy;
    editorOptionsAnalysis: IStandaloneEditorConstructionOptions = {
        language: 'json',
        contextmenu: false,
    };

    arrList: ISupportedAPIParam[] = <any>[];
    autoParam: boolean;
    idCounter = 0;

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private generalS: GeneralCS,
    ) {
    }

    showModal(bulkEditArgument, param, cb) {
        this.arrList = [];
        this.idCounter = 0;
        if (bulkEditArgument.length) {
            for (const i of bulkEditArgument) {
                if (i) {
                    i.id = this.idCounter++;
                    this.arrList.push(i);
                }
            }
        }
        this.cb = cb;
        this.autoParam = param;
        const outPutArray = this.arrList.map(({ name, value }) => ({
            name,
            value,
        }));
        if (outPutArray.length > 0) {
            this.editorAnalysis.setValue(JSON.stringify(outPutArray, null, 4));
        }
        $('#idEditGeneratorForm').modal('show');
    }

    hideModal() {
        this.cb = undefined;
        $('#idEditGeneratorForm').modal('hide');
    }

    generateBulkEdit() {
        let objName, objValue, objType, objRequired, objReadonlyKey, objReadonlyValue, objNonRemovable, id;
        let objValueArr = [];
        let arr: ISupportedAPIParam = <any>[];
        let finalArr = <any>[];
        let objArr = JSON.parse(this.editorAnalysis.getValue());
        objArr = objArr.filter((item) => item.name !== '' && item.name !== null && item.name !== undefined);
        const uniqArr = _.uniqBy(objArr, 'name');
        if (uniqArr.length !== objArr.length) return this.ns.showWarning('Can not add duplicate name.');
        if (!this.autoParam && objArr.length > this.arrList.length) return this.ns.showWarning('Can not add new data');
        for (const m of objArr) {
            let tempObj = <any>this.arrList;
            tempObj = tempObj.filter(j => j.name === m.name);
            if (tempObj.length > 0) {
                const r = tempObj[0];
                if (r.readonlyKey === true) objName = r.name.trim().toString();
                else objName = m.name;
                if (r.readonlyValue === true) {
                    objValue = r.value.trim().toString();
                    if (objName === EHeader.AUTHORIZATION_AM) objValue = r.valueTemp?._id;
                } else if ((objName === EHeader.RESPONSE_CASE || objName === EHeader.RESPONSE_OBJECT_TYPE || objName === EHeader.GET_ENCRYPTED_DATA || objName === EHeader.CONTENT_TYPE_RESPONSE || objName === EHeader.CACHE_CONTROL) && r.type === 'dropdown') {
                    const a = r.valueArr.filter(l => l === m.value);
                    if (a.length) objValue = m.value;
                    else if (!a.length) objValue = r.value;
                } else if ((objName === EHeader.META || objName === 'getTotalCount') && r.type === 'boolean') {
                    if (m.value === 'true' || m.value === 'false' || m.value === true || m.value === false) objValue = m.value;
                    else objValue = r.value;
                } else objValue = m.value;
                objType = r.type;
                id = r.id;
                objRequired = r.required;
                objReadonlyKey = r.readonlyKey;
                objReadonlyValue = r.readonlyValue;
                objNonRemovable = r.nonRemovable;
                if (r.readonlyValue === true) {
                    objValueArr = r.valueArr;
                    if (objName === EHeader.AUTHORIZATION_AM) objValueArr = r.valueTemp;
                } else if (objName === EHeader.AUTHORIZATION_AM_USER) {
                    objValueArr = r.valueTemp;
                } else objValueArr = r.valueArr;
            } else {
                objName = m.name;
                objValue = m.value;
                id = m.id;
                objType = ESupportedAPIParamType.text;
                objRequired = objReadonlyKey = objReadonlyValue = objNonRemovable = false;
                objValueArr = [];
            }
            arr = {
                name: objName,
                value: objValue,
                type: objType,
                required: objRequired,
                readonlyKey: objReadonlyKey,
                readonlyValue: objReadonlyValue,
                nonRemovable: objNonRemovable,
                isChecked: m.isChecked ? m.isChecked : true,
                id,
            };
            let objNew;
            if (objName === EHeader.AUTHORIZATION_AM || objName === EHeader.AUTHORIZATION_AM_USER) objNew = { valueTemp: objValueArr };
            else objNew = { valueArr: objValueArr };
            arr = {
                ...arr,
                ...objNew,
            };
            finalArr.push(arr);
        }
        let reqObj = <any>this.arrList;
        reqObj = reqObj.filter(r => r.required === true || r.nonRemovable === true || r.readonlyKey === true || r.readonlyValue === true);
        reqObj.forEach(k => {
            const b = _.find(finalArr, ['name', k.name]);
            if (!_.isObject(b)) finalArr.push(k);
        });
        if (!this.autoParam && finalArr.length > this.arrList.length) return this.ns.showWarning('Can not edit name value.');
        finalArr = _.orderBy(finalArr, [(item: ISupportedAPIParam) => item.id], [IOrderByProps.asc]);
        if (this.autoParam) {
            finalArr.push({
                name: '',
                type: ESupportedAPIParamType.text,
                required: false,
                readonlyKey: false,
                readonlyValue: false,
                nonRemovable: false,
                isChecked: true,
            });
        }
        this.cb(finalArr);
        this.cb = undefined;
        this.hideModal();
    }

    ngOnInit(): void {
    }

    ngOnDestroy(): void {
        this.cb = undefined;
        this.generalS.unsubscribe(this.subscriptions);
    }
}
