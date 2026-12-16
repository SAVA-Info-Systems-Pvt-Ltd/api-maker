import { ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { IAmEvent, IAmEvent_P, ITriggerOnApi } from 'src/app/interfaces/shared/models/IAmEvent';
import { AmEventS } from 'src/app/services/models/am-event.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { IAmEventProps, IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { EAPICategory } from '../../../../enums/shared/EAPICategory';
import { ICustomApi } from '../../../../interfaces/shared/models/ICustomApi';
import { IInstance } from '../../../../interfaces/shared/models/IInstance';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { FunctionS } from '../../../../services/models/function.s';
import { EventTriggerModalC } from './event-trigger-modal/event-trigger-modal.c';
import { EGitSyncType } from 'src/app/enums/shared/git/EGitSyncType';

@Component({
    selector: 'app-w-event-man-form',
    templateUrl: './event-man-form.c.html',
})
export class EventManFormC implements OnInit, OnDestroy {
    EGitSyncType = EGitSyncType;
    @Input() data: IFormDataInstance<IAmEvent>;
    @Input('id') id: string;

    loading = { form: false };
    EFormMode = EFormMode;
    form: FormGroup;
    subscriptions: ISubscription[] = [];
    apiGridsRows: ITriggerOnApi [] = [];
    instanceMap: { [_id: string]: IInstance } = {};
    customAPIMap: { [_id: string]: ICustomApi } = {};
    EAPICategory = EAPICategory;
    // categoryMap: { [name: string]: ITriggerOnApi[] } = {};
    dataItem: IFormDataInstance<ITriggerOnApi> = {
        eventChannel: new EventEmitter(),
    };

    @ViewChild('eventTriggerModalC') eventTriggerModalC: EventTriggerModalC;

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private amEventS: AmEventS,
        private generalS: GeneralCS,
        public constantsS: ConstantsS,
        public eventCenterS: EventCenterS,
        private authCS: AuthCS<IUser>,
        public functionS: FunctionS,
        public cd: ChangeDetectorRef,
    ) {
    }

    ngOnInit(): void {
        this.createForm();
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            this.form.enable();
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE) {
                const res = await this.amEventS.getById<IAmEvent>(this.data.formData._id).toPromise();
                this.form.reset();
                this.form.patchValue(res.data);
                this.eventCenterS.eventTrigger.triggerOnApisArr = [];
                await this.loadETriggerTable(res.data.triggerOnApis);
            } else if (data.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                const res = await this.amEventS.getById<IAmEvent>(this.data.formData._id).toPromise();
                this.form.reset();
                this.form.patchValue(res.data);
                this.form.disable();
                await this.loadETriggerTable(res.data.triggerOnApis);
            } else if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
                this.form.reset();
                this.resetData();
            }
        }));

        this.subscriptions.push(this.eventCenterS.eventListenersSavedAndUpdate.subscribe(async (res: any) => {
            if (res) await this.save(res);
        }));
    }

    createForm() {
        this.form = this.fb.group(<IAmEvent_P>{
            name: <any>[null, [Validators.required]],
            isAutomaticallyTriggerOnApiHit: <any>[null, []],
        });
    }

    showModal() {
        $('#' + this.id).modal('show');
    }

    hideModal() {
        $('#' + this.id).modal('hide');
    }

    async save(amEventToSave?: IAmEvent, event?: Event) {
        if (amEventToSave) {
            event?.stopImmediatePropagation();

            // The form of a listener sends the listener it saved : the listener is in the list of the event chosen
            // already (added there, or changed in place), and that event is what is saved.
            // A row of the grid sends its event. The rows are projected : the event read in full for the panels is
            // used when it is that event, else that event is read in full (another row of a multiple choice).
            const loaded = this.eventCenterS.amEvents.selectedEvents.value[0];
            const ofListenerForm = !!loaded && 'apiCodeStr' in amEventToSave;
            let saveMe: IAmEvent;
            if (ofListenerForm) {
                saveMe = Object.assign({}, loaded);
            } else {
                const full: IAmEvent = loaded?._id === amEventToSave._id
                    ? loaded
                    : (await this.amEventS.getById<IAmEvent>(amEventToSave._id).toPromise()).data;
                saveMe = Object.assign({}, amEventToSave, full || {});
            }
            saveMe.user = <any>this.authCS.getUserId();
            if (!this.checkValidListeners(saveMe)) return;
            const res = await this.amEventS.put<IAmEvent>(saveMe._id, saveMe, { select: IModelBaseProps._id }).toPromise();
            if (res && res.success) {
                this.ns.showSuccess(this.constantsS.amEvents.editSuccess);
                this.data.eventChannel.emit({
                    action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
                });
            }
        } else {
            const formData: IAmEvent = this.form.getRawValue();
            let amEvent: IAmEvent;

            if (this.data.formData && this.data.formData._id) amEvent = <any>(await this.amEventS.getById(this.data.formData._id).toPromise()).data;
            else amEvent = <any>{};

            const saveMe = Object.assign({}, amEvent, formData);
            saveMe.user = <any>this.authCS.getUserId();
            saveMe.triggerOnApis = this.eventCenterS.eventTrigger.triggerOnApisArr || [];

            try {
                this.loading.form = true;

                let res;
                if (!this.checkValidListeners(saveMe)) return;
                if (this.data.mode === EFormMode.ADD) res = await this.amEventS.post<IAmEvent>(saveMe).toPromise();
                else if (this.data.mode === EFormMode.EDIT) {
                    saveMe.eventListeners = (this.eventCenterS.amEvents.selectedEvents.value[0] || <IAmEvent>{}).eventListeners;
                    res = await this.amEventS.put<IAmEvent>(saveMe._id, saveMe, { select: IModelBaseProps._id }).toPromise();
                }

                if (this.data.mode === EFormMode.ADD) this.ns.showSuccess(this.constantsS.amEvents.addSuccess);
                else this.ns.showSuccess(this.constantsS.amEvents.editSuccess);
                this.data.eventChannel.emit({
                    action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
                });
            } catch (e) {
                console.log(e);
                this.ns.showErrorFromResponse(e.error || e, 'Unable to save event.');
            }
            this.loading.form = false;
        }
    }

    checkValidListeners(saveMe: IAmEvent) {
        const listenerNames = _.uniq(_.map(saveMe.eventListeners, IAmEventProps.name));
        if (listenerNames && saveMe && saveMe.eventListeners && listenerNames.length !== saveMe.eventListeners.length) {
            this.ns.showError('Please provide unique names for listeners.');
            saveMe.eventListeners.pop(); // Remove last listener as it is not unique
            return false;
        }
        return true;
    }

    async showEventTriggerModel() {
        this.dataItem.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.eventTriggerModalC.showModal();
    }

    async loadETriggerTable(triggerOnApis: ITriggerOnApi[]) {
        this.resetData();
        this.eventCenterS.eventTrigger.triggerOnApisArr = triggerOnApis;
        // this.categoryMap = <any>_.groupBy(this.eventCenterS.eventTrigger.triggerOnApisArr, ITriggerOnApiProps.apiCategory);
        this.apiGridsRows = triggerOnApis;
        this.cd.detectChanges();
    }

    async loadETriggerData(newSelectedApis: ITriggerOnApi[]) {
        const newUniqueArr = [];
        for (const item of newSelectedApis) {
            if (item.apiCategory === EAPICategory.INSTANCES) {
                const foundInTable = _.find(this.apiGridsRows, {
                    instanceName: item.instanceName,
                    databaseName: item.databaseName,
                    collectionName: item.collectionName,
                    instanceApiName: item.instanceApiName,
                });
                if (!foundInTable) newUniqueArr.push(item);
            } else if (item.apiCategory === EAPICategory.CUSTOM_APIS) {
                const foundInTable = _.find(this.apiGridsRows, {
                    customApiName: item.customApiName,
                });
                if (!foundInTable) newUniqueArr.push(item);
            } else if (item.apiCategory === EAPICategory.SYSTEM_APIS) {
                const foundInTable = _.find(this.apiGridsRows, {
                    systemApiName: item.systemApiName,
                });
                if (!foundInTable) newUniqueArr.push(item);
            }
        }

        await this.loadETriggerTable([...this.apiGridsRows, ...newUniqueArr]);
    }

    resetData() {
        this.instanceMap = {};
        this.eventCenterS.eventTrigger.triggerOnApisArr = [];
        // this.categoryMap = {};
        this.apiGridsRows = [];
        this.customAPIMap = {};
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
