import { ChangeDetectionStrategy, ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, Output } from '@angular/core';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EFormMode } from '../../enums/EFormMode';
import { IFormDataInstance } from '../../enums/IFormDataInstance';
import { ConstantsCS } from '../../services/constants-c.s';
import { EventCenterCS } from '../../services/event-center-c.s';
import { FEStoreCS } from '../../services/fe-store-c.s';
import { GeneralCS } from '../../services/general-c.s';

@Component({
    selector: 'app-sandbox-settings-pkg-versions-modal',
    templateUrl: './sandbox-settings-pkg-versions-modal.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class SandboxSettingsPkgVersionsModalC implements OnInit, OnDestroy {
    @Output('installed') versionInstalled = new EventEmitter();
    @Input('dependencies') dependencies: any;
    @Input() data: IFormDataInstance<any>;
    @Input('modalId') modalId: string;
    @Input('hostAndPort') hostAndPort: string;

    rows: any[] = [];

    selectedVersion: any;
    isActive = true;
    EFormMode = EFormMode;

    loading = { form: false };
    subscriptions: ISubscription[] = [];
    pkg: string;
    @Output() hideLibraryModelEventEmitter = new EventEmitter<any>();
    @Output() saveUpdateSandboxDep = new EventEmitter<any>();

    constructor(
        public cd: ChangeDetectorRef,
        public notificationCS: NotificationCS,
        public cs: ConstantsCS,
        private eventCenterCS: EventCenterCS,
        public generalS: GeneralCS,
        private feStoreCS: FEStoreCS,
    ) {
    }

    ngOnInit(): void {
    }

    async installPackage() {
        try {
            const sandboxDependency = {
                name: this.pkg,
                version: this.selectedVersion.name,
                active: this.isActive,
            };
            if (this.data.mode === EFormMode.ADD) {
                this.eventCenterCS.sandboxDep.next(sandboxDependency);
            } else if (this.data.mode === EFormMode.EDIT) {
                const data = Object.assign(this.data.formData, sandboxDependency);
                this.eventCenterCS.sandboxDep.next(data);
            }
            this.saveUpdateSandboxDep.emit(this.data.mode === EFormMode.ADD ? EFormMode.ADD : EFormMode.EDIT);
            this.hideModal();
            // this.hideLibraryModelEventEmitter.emit();
        } catch (e) {
            this.notificationCS.showErrorFromResponse(e.error || e, this.cs.sandbox.install);
        }
    }

    showModal() {
        $(`#${this.modalId}`).modal('show');
    }

    setDataInUI() {
        if (this.data.mode === EFormMode.EDIT) {
            this.isActive = this.data.formData.active;
            const j = this.rows.findIndex(a => a.name === this.data.formData.version);
            this.selectedVersion = this.rows[j];
            this.cd.detectChanges();
        } else if (this.data.mode === EFormMode.ADD) {
            // The dropdown shows its first option (the latest version) when nothing is selected : select it for real,
            // or the button saves a version the model does not have.
            this.selectedVersion = this.rows[0];
            this.isActive = true;
            this.cd.detectChanges();
        }
    }

    hideModal() {
        $(`#${this.modalId}`).modal('hide');
    }

    async showPkgVersions(pkg: string) {
        this.pkg = pkg;
        this.showModal();
        this.loading.form = true;
        this.rows = [];
        this.cd.detectChanges();
        setTimeout(async () => {
            try {
                const resp: any = await this.feStoreCS.getNpmPackageVersions(this.hostAndPort, this.pkg);
                if (resp.success) {
                    this.rows = resp.data.map(o => {
                        return { name: o };
                    }).reverse();
                    setTimeout(async () => {
                        this.setDataInUI();
                    });
                } else this.notificationCS.showError(resp.message);
            } catch (e) {
            }
            this.loading.form = false;
            this.cd.detectChanges();
        });
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
