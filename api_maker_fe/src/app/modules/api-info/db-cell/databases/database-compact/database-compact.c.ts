import { ChangeDetectorRef, Component, Input } from '@angular/core';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ICollectionCompactStat, IDatabaseCompactReport, IInstanceCompactDatabase, IInstanceCompactReport } from 'src/app/interfaces/shared/db/IDatabaseCompact';
import { InstanceS } from 'src/app/services/models/instance.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';

export interface IDatabaseCompactPayload {
    instanceName: string;
    /** Left out to compact every database of the instance. */
    database?: string;
}

/** A row of the grids : a collection, with the key which tells it apart from the same name in another database. */
type ICompactRow = ICollectionCompactStat & { key?: string };

@Component({
    selector: 'app-w-database-compact',
    templateUrl: './database-compact.c.html',
    styles: [`
        .compact-panel-header { height: 30px; font-size: 12px; letter-spacing: 0.4px; }
        .compact-summary { padding: 0.55rem 0.9rem; }
        .compact-summary .dlg-stat { min-width: 9rem; }
        .compact-notes { padding: 0.5rem 0.9rem; max-height: 84px; overflow-y: auto; display: flex; flex-direction: column; gap: 0.35rem; }
    `],
})
export class DatabaseCompactC {
    @Input() modalId = 'idDatabaseCompactModal';

    payload: IDatabaseCompactPayload;
    rows: ICompactRow[] = [];
    report: IDatabaseCompactReport | IInstanceCompactReport;
    /** The databases of an instance which were skipped or failed as a whole. */
    noticedDatabases: IInstanceCompactDatabase[] = [];

    /** true once a compact run finished, which is what fills the right side panel. */
    isCompacted = false;
    loading = {
        stats: false,
        compact: false,
    };

    gridKey = 'key';

    constructor(
        private instanceS: InstanceS,
        private notificationS: NotificationCS,
        private confirmationService: ConfirmationService,
        public constantsS: ConstantsS,
        private cd: ChangeDetectorRef,
    ) {
    }

    async showModal(payload: IDatabaseCompactPayload) {
        this.payload = payload;
        this.rows = [];
        this.report = undefined;
        this.noticedDatabases = [];
        this.isCompacted = false;
        this.loading = {
            stats: false,
            compact: false,
        };

        $(`#${this.modalId}`).modal('show');
        this.cd.detectChanges();
        await this.loadStats();
    }

    hideModal() {
        $(`#${this.modalId}`).modal('hide');
    }

    /** true when the dialog compacts every database of an instance, false for a single database. */
    get isInstance() {
        return !this.payload?.database;
    }

    /** The height the notes of the databases take above the grids, as their style caps it. */
    get notesHeight() {
        return Math.min(84, 16 + this.noticedDatabases.length * 34);
    }

    get databaseCount() {
        return (this.report as IInstanceCompactReport)?.databaseCount || 0;
    }

    async loadStats() {
        this.loading.stats = true;
        try {
            const res = this.isInstance
                ? await this.instanceS.getInstanceCompactStats(this.payload.instanceName)
                : await this.instanceS.getDatabaseCompactStats(this.payload.instanceName, this.payload.database);
            if (res.success) {
                this.report = res.data;
                this.rows = this.keyed(this.report.collections || []);
                this.noticeDatabases();
            } else this.notificationS.showErrorFromResponse(res, this.constantsS.database.compactStatsError);
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
        }
        this.loading.stats = false;
        this.cd.detectChanges();
    }

    compactConfirm() {
        this.confirmationService.confirm({
            message: this.isInstance
                ? this.constantsS.database.compactInstanceConfirm(this.payload.instanceName)
                : this.constantsS.database.compactConfirm(this.payload.database),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.compact();
            },
        });
    }

    async compact() {
        this.loading.compact = true;
        this.cd.detectChanges();
        try {
            const res = this.isInstance
                ? await this.instanceS.compactInstance(this.payload.instanceName)
                : await this.instanceS.compactDatabase(this.payload.instanceName, this.payload.database);
            if (res.success) {
                this.applyReport(res.data);
                this.isCompacted = true;
                const failedDatabases = (this.report as IInstanceCompactReport).failedDatabaseCount || 0;
                if (this.report.failedCount || failedDatabases) {
                    const failed = [
                        this.report.failedCount ? `${this.report.failedCount} failed collection(s)` : '',
                        failedDatabases ? `${failedDatabases} failed database(s)` : '',
                    ].filter(o => !!o).join(' and ');
                    this.notificationS.showWarning(`Compact finished with ${failed}.`);
                } else this.notificationS.showSuccess(this.isInstance ? this.constantsS.database.compactInstanceSuccess : this.constantsS.database.compactSuccess);
            } else this.notificationS.showErrorFromResponse(res, this.isInstance ? this.constantsS.database.compactInstanceError : this.constantsS.database.compactError);
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
        }
        this.loading.compact = false;
        this.cd.detectChanges();
    }

    /** The rows with their key : the collection name, after its database in the report of an instance. */
    private keyed(rows: ICompactRow[]) {
        for (const row of rows) row.key = `${row.database || ''}/${row.name}`;
        return rows;
    }

    /** The databases of an instance which were skipped or failed as a whole, shown above the grids. */
    private noticeDatabases() {
        const databases = (this.report as IInstanceCompactReport)?.databases || [];
        this.noticedDatabases = databases.filter(o => o.skippedReason || o.success === false);
    }

    /**
     * Merges the compact result into the already rendered rows by collection key, so both panels keep
     * showing the same collections in the same order even if the server returns a different ordering.
     */
    private applyReport(report: IDatabaseCompactReport | IInstanceCompactReport) {
        const reportRowMap: { [key: string]: ICompactRow } = _.keyBy(this.keyed(report.collections || []), this.gridKey);

        for (const row of this.rows) {
            const reportRow = reportRowMap[row.key];
            if (!reportRow) continue;
            Object.assign(row, reportRow);
            delete reportRowMap[row.key];
        }

        // Collections created between opening the dialog and running compact are appended at the end.
        for (const key of Object.keys(reportRowMap)) this.rows.push(reportRowMap[key]);

        this.report = report;
        this.report.collections = this.rows;
        this.noticeDatabases();
    }

    formatBytes(bytes: number) {
        if (!bytes || bytes < 0) return '0 B';
        const sizes = ['B', 'KB', 'MB', 'GB', 'TB'];
        const i = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), sizes.length - 1);
        if (i === 0) return `${bytes} B`;
        return `${(bytes / (1024 ** i)).toFixed(1)} ${sizes[i]}`;
    }

    formatDuration(durationMS: number) {
        if (!durationMS) return '0s';
        if (durationMS < 1000) return `${durationMS}ms`;
        if (durationMS < 60000) return `${(durationMS / 1000).toFixed(1)}s`;
        return `${Math.floor(durationMS / 60000)}m ${Math.round((durationMS % 60000) / 1000)}s`;
    }
}
