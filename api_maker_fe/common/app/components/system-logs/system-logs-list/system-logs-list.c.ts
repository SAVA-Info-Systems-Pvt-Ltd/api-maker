import { ChangeDetectionStrategy, ChangeDetectorRef, Component, Input, OnDestroy, OnInit } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { IModelBaseProps } from '../../../../assets/schema-types/InterfaceProps';
import { IQueryFormat } from '../../../../assets/schema-types/types';
import { EAmSystemLogType } from '../../../enums/shared/EAmSystemLogType';
import { IBaseDropdown } from '../../../interfaces/shared/IBaseDropdown';
import { IAmSystemLog, IAmSystemLog_S } from '../../../interfaces/shared/models/IAmSystemLog';
import { IUser } from '../../../interfaces/shared/models/IUser';
import { AuthCS } from '../../../services/auth-c.s';
import { ConstantsCS } from '../../../services/constants-c.s';
import { DataProviderCS } from '../../../services/data-provider-c.s';
import { EventCenterCS } from '../../../services/event-center-c.s';
import { FEStoreCS } from '../../../services/fe-store-c.s';
import { systemLogLook, systemLogPreview } from '../system-log-look';
import { SYSTEM_LOGS_TOKENS } from '../system-logs.styles';

declare let moment: any;

/** A log as the list shows it : the line it ended with, computed once. */
interface ISystemLogRow extends IAmSystemLog {
    preview?: string;
}

interface ISystemLogDay {
    label: string;
    rows: ISystemLogRow[];
}

@Component({
    selector: 'app-system-logs-list',
    templateUrl: './system-logs-list.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
    styles: [SYSTEM_LOGS_TOKENS, `
        :host { display: block; height: 100%; min-height: 0; }
        .sl-list { position: relative; display: flex; flex-direction: column; height: 100%; min-height: 0; }
        .sl-list-head { display: flex; align-items: center; gap: 8px; padding: 10px 12px; border-bottom: 1px solid var(--sl-hair); }
        .sl-list-title { display: inline-flex; align-items: center; gap: 7px; font-size: 12.5px; font-weight: 700; color: var(--content-secondary); }
        .sl-list-title i { color: var(--sl-info); }
        .sl-count { min-width: 22px; padding: 0 7px; border-radius: 999px; font-size: 11px; font-weight: 700; line-height: 20px; text-align: center; color: var(--content-secondary); background: rgba(var(--sl-info-rgb), .12); font-variant-numeric: tabular-nums; }
        .sl-items { flex: 1 1 auto; min-height: 0; overflow: auto; padding: 0 8px 12px; outline: none; }
        .sl-day { position: sticky; top: 0; z-index: 1; padding: 12px 6px 6px; font-size: 10.5px; font-weight: 800; letter-spacing: .08em; text-transform: uppercase; color: var(--content-muted); background: var(--sl-pane); }
        .sl-item { position: relative; display: flex; gap: 11px; padding: 9px 10px; margin-bottom: 3px; border-radius: 10px; border: 1px solid transparent; cursor: pointer; transition: background-color .12s, border-color .12s; }
        .sl-item:hover { background: var(--surface-hover); }
        .sl-item.selected { background: rgba(var(--sl-info-rgb), .1); border-color: rgba(var(--sl-info-rgb), .38); }
        .sl-item.selected::before { content: ''; position: absolute; left: -1px; top: 11px; bottom: 11px; width: 3px; border-radius: 3px; }
        .sl-items:focus-visible .sl-item.selected { box-shadow: 0 0 0 3px var(--sl-glow); }
        .sl-item-icon { flex: 0 0 auto; width: 34px; height: 34px; border-radius: 10px; display: inline-flex; align-items: center; justify-content: center; font-size: 16px; color: var(--sl-good); background: rgba(var(--sl-good-rgb), .12); border: 1px solid rgba(var(--sl-good-rgb), .3); }
        .sl-item.ko .sl-item-icon { color: var(--sl-bad); background: rgba(var(--sl-bad-rgb), .12); border-color: rgba(var(--sl-bad-rgb), .32); }
        .sl-item-body { flex: 1 1 auto; min-width: 0; }
        .sl-item-top { display: flex; align-items: center; gap: 8px; }
        .sl-item-title { flex: 1 1 auto; min-width: 0; font-size: 12.5px; font-weight: 700; color: var(--content-primary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
        .sl-item-time { margin-top: 1px; font-size: 11px; color: var(--content-tertiary); font-variant-numeric: tabular-nums; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
        .sl-item-preview { margin-top: 5px; padding: 3px 7px; border-radius: 6px; background: var(--surface-inset); font-family: "JetBrains Mono", SFMono-Regular, Menlo, Monaco, Consolas, monospace; font-size: 10.5px; color: var(--content-tertiary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
        .sl-item.ko .sl-item-preview { color: var(--sl-bad); background: rgba(var(--sl-bad-rgb), .07); }
        .sl-empty { display: flex; flex-direction: column; align-items: center; gap: 6px; padding: 48px 18px; text-align: center; font-size: 12px; color: var(--content-tertiary); }
        .sl-empty-icon { width: 52px; height: 52px; border-radius: 16px; display: inline-flex; align-items: center; justify-content: center; margin-bottom: 6px; font-size: 20px; color: var(--sl-info); background: rgba(var(--sl-info-rgb), .12); border: 1px solid rgba(var(--sl-info-rgb), .28); }
        .sl-empty b { font-size: 13.5px; color: var(--content-primary); }
    `],
})
export class SystemLogsListC implements OnInit, OnDestroy {
    @Input() projectType: string;
    @Input('hostAndPort') hostAndPort: string;
    @Input('isModalVisible') isModalVisible: boolean;

    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    EAmSystemLogType = EAmSystemLogType;

    rows: ISystemLogRow[] = [];
    rowsMap: { [_id: string]: IAmSystemLog } = {};
    days: ISystemLogDay[] = [];
    showAll: boolean = false;

    selectedRows: IAmSystemLog[] = [];
    gridKey = IModelBaseProps._id;
    filterOptions: IBaseDropdown[] = [];
    selectedFilter: IBaseDropdown = this.filterOptions[0];

    constructor(
        private feStoreCS: FEStoreCS,
        private generalS: GeneralCS,
        private notificationS: NotificationCS,
        public constantsCS: ConstantsCS,
        public eventCenterCS: EventCenterCS,
        private authCS: AuthCS<IUser>,
        public cd: ChangeDetectorRef,
        private confirmationService: ConfirmationService,
        public dataProviderCS: DataProviderCS,
    ) {
    }

    ngOnInit() {
        this.filterOptions = this.dataProviderCS.getSystemLogsDropdownForAM();
    }

    async loadGridDataApiCall() {
        if (!this.authCS.gUser) return;
        if (!this.isModalVisible) return;

        this.loading.grid = true;
        this.cd.detectChanges();
        const findObj = <IAmSystemLog>{
            user: this.authCS.gUser._id,
        };
        const querySysLogs: IQueryFormat = {
            find: findObj,
            sort: <IAmSystemLog_S>{ createdAt: -1 },
        };
        if (this.selectedFilter?.value !== 'ALL') findObj.systemLogType = <any>this.selectedFilter?.value;

        const res = await this.feStoreCS.querySystemLogs<any>(this.hostAndPort, querySysLogs).toPromise();
        if (res) {
            this.rows = res.data;
            for (const row of this.rows) row.preview = systemLogPreview(row.logStr, row.errorStr, row.successOfImageBuild);
            this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
            this.days = this.groupByDay(this.rows);
            // the newest log opens on its own : the list is there to go back in time
            if (this.rows.length) this.select(this.rows[0]);
            else this.resetSelectedRows();
        }
        this.loading.grid = false;
        this.cd.detectChanges();
    }

    /** Today, Yesterday, the day of the week for the last seven days, then the date. */
    private groupByDay(rows: ISystemLogRow[]): ISystemLogDay[] {
        const days: ISystemLogDay[] = [];
        const today = moment().startOf('day');
        for (const row of rows) {
            const day = moment(row.createdAt).startOf('day');
            const ago = today.diff(day, 'days');
            const label = ago === 0 ? 'Today' : ago === 1 ? 'Yesterday' : day.format(ago < 7 ? 'dddd' : 'ddd, DD MMM YYYY');
            const last = days[days.length - 1];
            if (last && last.label === label) {
                last.rows.push(row);
                continue;
            }
            days.push({
                label,
                rows: [row],
            });
        }
        return days;
    }

    look(type: string) {
        return systemLogLook(type);
    }

    fromNow(date: Date | string): string {
        return date ? moment(date).fromNow() : '';
    }

    isSelected(row: IAmSystemLog): boolean {
        return this.selectedRows[0]?._id === row._id;
    }

    select(row: IAmSystemLog) {
        this.selectedRows = [row];
        // before the log is sent out : the modal redraws on receiving it and must find this list marked
        this.cd.markForCheck();
        this.fillData().then();
    }

    /** ↑ / ↓ walk the logs once the list has the focus. */
    onKeydown(event: KeyboardEvent) {
        if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
        event.preventDefault();
        if (!this.rows.length) return;
        const at = this.rows.findIndex(r => this.isSelected(r));
        const next = event.key === 'ArrowDown' ? Math.min(this.rows.length - 1, at + 1) : Math.max(0, at - 1);
        this.select(this.rows[next]);
        setTimeout(() => (<HTMLElement>event.target).querySelector('.sl-item.selected')?.scrollIntoView({ block: 'nearest' }));
    }

    async removePermanentDialog() {
        this.confirmationService.confirm({
            message: this.constantsCS.systemLogs.removePermanentConfirm,
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        this.loading.grid = true;
        try {
            const res = await this.feStoreCS.permanentDeleteSystemLogs<IAmSystemLog>(this.hostAndPort, this.selectedRows[0]._id).toPromise();

            if (res) {
                this.notificationS.showSuccess(this.constantsCS.systemLogs.removePermanent);
                this.resetSelectedRows(); // make it 0 because currently selected row might not available.
                this.loadGridDataApiCall().then();
            }
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error, this.constantsCS.systemLogs.removePermanentError);
        }
        this.loading.grid = false;
        this.cd.detectChanges();
    }

    removeAllPermanentDialog() {
        this.confirmationService.confirm({
            message: this.constantsCS.systemLogs.removeAllPermanentConfirm,
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removeAllLogs();
            },
        });
    }

    async removeAllLogs() {
        this.loading.grid = true;
        try {
            const deleteData = { _id: { $in: _.map(this.rows, IModelBaseProps._id) } };
            const res = await this.feStoreCS.permanentDeleteAllSystemLogs<IAmSystemLog>(this.hostAndPort, deleteData).toPromise();

            if (res) {
                this.notificationS.showSuccess(this.constantsCS.systemLogs.removePermanent);
                this.resetSelectedRows(); // make it 0 because currently selected row might not available.
                this.loadGridDataApiCall();
            }
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error, this.constantsCS.systemLogs.removePermanentError);
        }
        this.loading.grid = false;
        this.cd.detectChanges();
    }

    resetSelectedRows() {
        this.selectedRows = [];
        this.eventCenterCS.systemLogs.next(null);
    }

    async itemSelected() {
        setTimeout(this.fillData.bind(this));
    }

    async fillData() {
        if (!this.selectedRows.length) {
            this.eventCenterCS.systemLogs.next(null);
            return;
        }
        const item = this.selectedRows[0];
        this.eventCenterCS.systemLogs.next(item);
    }

    filterDropdownChanged(event: any) {
        this.selectedFilter = event;
        this.loadGridDataApiCall().then();
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
