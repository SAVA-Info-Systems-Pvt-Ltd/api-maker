import { ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, Output, ViewEncapsulation } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';
import * as _ from 'lodash';
import { Subject } from 'rxjs';
import { ISubscription } from 'rxjs-compat/Subscription';
import { debounceTime } from 'rxjs/operators';
import { EHeader, ESupportedAPIParamType, ISupportedAPIParam } from '../../../assets/schema-types/types';
import { IApiUser } from '../../interfaces/shared/models/IApiUser';
import { IModelBase } from '../../interfaces/shared/models/IModelBase';
import { IName } from '../../interfaces/shared/models/IUtilityInterfaces';
import { ISupportedAPI } from '../../interfaces/shared/pages/api-list/ISupportedAPI';
import { ApiS } from '../../../../src/app/services/utils/api.s';
import { IAPIListTab } from '../../interfaces/shared/pages/api-list/IAPIListTab';
import { NotificationCS } from '../../services/notification-c.s';

@Component({
    selector: 'app-param-filler',
    templateUrl: './param-filler.c.html',
    encapsulation: ViewEncapsulation.None,
    styleUrls: ['./param-filler.c.scss'],
    // changeDetection: ChangeDetectionStrategy.OnPush, // do not use it, It causes issues.
})
export class ParamFillerC implements OnInit, OnDestroy {
    @Input() api: ISupportedAPI;
    @Input() tab: IAPIListTab;
    @Input() tabId: any;
    @Input() showFieldType: boolean = false;
    @Input() selectedTab;

    _params: ISupportedAPIParam[] = [];
    @Input() set params(value) {
        this._params = value; // do not assign empty array( || []) because it will not be assigned to actual property.
        for (const param of (this?._params || [])) {
            if (typeof param.isChecked === 'undefined') param.isChecked = true;
            param.value = typeof param.value !== 'undefined' ? param.value : param.defaultValue;
            this.dropdownSelected(param);
        }
        // every fresh set of headers arrives with x-custom-authorization empty, so the remembered token is put back here.
        this.generalS.setDefaultValueOfCustomAuthorizationHeader(this._params);
        this.subscribeToChange();
        this.keyUpAddParam();
    };

    _autoAddNew: boolean = true;
    @Input() set autoAddNew(value) {
        this._autoAddNew = value;
        this.subscribeToChange();
        this.keyUpAddParam();
    };

    @Input() user_authorizations: IName[] = [];
    @Input() am_authorizations: IApiUser[] = [];
    @Input() projectType: string;

    @Output() userSelected_ValueChange = new EventEmitter<IApiUser>();
    @Output('bulkEditEvent') bulkEditEventEventEmitter = new EventEmitter<any>();

    subscriptions: ISubscription[] = [];
    ESupportedAPIParamType = ESupportedAPIParamType;
    keyUpSubject: Subject<any> = new Subject();
    EHeader = EHeader;

    // if change detection is not working then check StoreApiListC -> init -> mergeQueryParams.
    // It assigns new object so cd breaks.
    nameInitial = ''; // it is required to detect changes in loop.
    queryParamClass;

    constructor(
        public generalS: GeneralCS,
        public apiS: ApiS,
        public cd: ChangeDetectorRef,
        public notificationCS: NotificationCS,
    ) {
        this.nameInitial = this.generalS.getRandomString(6);
    }

    ngOnInit(): void {
        if (this.projectType === 'AM') this.queryParamClass = 'overflow-hidden p-0 monaco-code-h';
        else this.queryParamClass = 'overflow-hidden p-0 store-testing-param-filter-h store-testing-header-query-param-filter-h';
        this.keyUpAddParam();
    }

    isSubscribed = false;

    subscribeToChange() {
        if (this.isSubscribed) return;
        this.subscriptions.push(this.keyUpSubject.pipe(debounceTime(300)).subscribe(() => {
            if (!this?._params?.length && !this._autoAddNew) return;
            if (!this._autoAddNew) {
                const backup = _.filter(this._params, (o) => o.nonRemovable);
                this._params.length = 0;
                this._params.push(...backup);
            } else {
                const lastParam = _.last(this._params);
                if (!lastParam || (lastParam.value || lastParam.name)) this._params.push(this.getEmptyRow());
            }
        }));
        this.cd.detectChanges();
        this.isSubscribed = true;
    }

    keyUpAddParam() {
        this.keyUpSubject.next(undefined);
    }

    private getEmptyRow(): ISupportedAPIParam {
        return {
            name: '',
            type: ESupportedAPIParamType.text,
            required: false,
            readonlyKey: false,
            readonlyValue: false,
            nonRemovable: false,
            isChecked: true,
        };
    }

    dropdownSelected(item: ISupportedAPIParam) {
        const selectedItem: IModelBase = item.valueTemp;
        if (!selectedItem) return;

        if (item.name === EHeader.AUTHORIZATION_AM) item.value = selectedItem._id;
        else if (item.name === EHeader.AUTHORIZATION_AM_USER) item.value = item.valueTemp.name;
        else item.value = selectedItem._id;
    }

    /**
     * Remembers x-custom-authorization as it is typed. Called for every text param, so the name is checked here
     * rather than in the template.
     */
    paramValueChanged(item: ISupportedAPIParam, value: string) {
        if (item.name !== EHeader.AUTHORIZATION_CUSTOM) return;
        this.generalS.saveCustomAuthorizationHeaderValue(value);
    }

    /** Bulk edit rewrites the rows in place, so the value has to be picked up from the list afterwards. */
    saveCustomAuthorizationValueFromParams() {
        const customAuthParam = _.find(this._params || [], (o) => o.name === EHeader.AUTHORIZATION_CUSTOM);
        if (customAuthParam) this.generalS.saveCustomAuthorizationHeaderValue(customAuthParam.value);
    }

    /** The label of a file param : the chosen file names, or a hint while none is chosen. */
    fileLabel(item: ISupportedAPIParam): string {
        const files: File[] = Array.isArray(item.value) ? item.value : (item.value instanceof File ? [item.value] : []);
        if (files.length) return files.map(o => o.name).join(', ');
        return item.type === ESupportedAPIParamType.file ? 'Choose file' : 'Choose files';
    }

    removeParamFromList(event, item: ISupportedAPIParam) {
        if (this._params.length === 1) {
            this._params.length = 0;
            this._params.push(this.getEmptyRow());
        } else this._params.splice(this._params.indexOf(item), 1);
    }

    async refreshUsersDropdown(dataItem: ISupportedAPIParam) {
        this.user_authorizations = await this.apiS.getUserAuthorizationUserList(this.api, <any>this.tab);
        if (this.user_authorizations?.length) {
            const firstDataItem: any = this.user_authorizations[0];
            dataItem.valueTemp = firstDataItem;
            this.dropdownSelected(dataItem);
        }
        this.notificationCS.showSuccess(`${EHeader.AUTHORIZATION_AM_USER} data refreshed successfully.`);
    }

    bulkEditEvent() {
        this.bulkEditEventEventEmitter.emit();
    }

    async userSelected_ValueChangeEvent(dataItem: ISupportedAPIParam) {
        const apiUser = dataItem.valueTemp;
        this.userSelected_ValueChange.emit(apiUser);
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
