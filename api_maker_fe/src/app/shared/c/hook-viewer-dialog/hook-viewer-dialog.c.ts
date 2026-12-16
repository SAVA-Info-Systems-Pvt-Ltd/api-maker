import { ChangeDetectionStrategy, ChangeDetectorRef, Component, Input, ViewChild } from '@angular/core';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { AuthCS } from 'common/app/services/auth-c.s';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { CM_NO_UNDO, cmAction, cmTarget, confirmMessage } from 'common/app/utils/confirm-message';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { environment } from 'src/environments/environment';
import { EAPICategory } from 'src/app/enums/shared/EAPICategory';
import { EMonacoLanguage } from 'src/app/enums/shared/EMonacoLanguage';
import { IApiHook } from 'src/app/interfaces/shared/models/IApiVersion';
import { IGroup, IGroup_P } from 'src/app/interfaces/shared/models/IGroup';
import { IUser } from 'src/app/interfaces/shared/models/IUser';
import { GroupS } from 'src/app/services/models/group.s';
import { InstanceS } from 'src/app/services/models/instance.s';
import { MoveS } from 'src/app/services/utils/move.s';
import { MonacoCS } from 'common/app/services/monaco-c.s';
import { IPrePostHookProps } from 'src/assets/schema-types/InterfaceProps';
import { editor } from '../../../../types/monaco/monaco';
import { MonacoEditorProxy } from '../../../../../common/app/interfaces/shared/MonacoEditorProxy';
import { EFormMode } from '../../../../../common/app/enums/EFormMode';

import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;

export interface IHookViewerPayload {
    title: string;
    hookType: 'pre' | 'post';
    hooks: IApiHook[];
    /** When set, only hooks whose groupNames includes this value are shown (read-only view). */
    groupFilter?: string;
    /** Called with the full (mutated) hooks array whenever a save/delete occurs. changed=false means no fields were modified. */
    saveFn: (hooks: IApiHook[], changed: boolean) => Promise<void>;
}

type PanelMode = 'view' | 'edit' | 'add';

@Component({
    selector: 'app-hook-viewer-dialog',
    templateUrl: './hook-viewer-dialog.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
    styles: [`
        .hook-list-item { transition: background-color 0.1s; min-height: 36px; box-sizing: border-box; }
        .hook-list-item:not(.hook-list-item--active):hover { background-color: rgba(var(--am-blue-66-rgb), .1); }
        /* Selected hook — brand blue->green wash (was the PrimeNG theme's maroon #610000). */
        .hook-list-item--active {
            background-color: var(--am-slate-17);
            background-image: linear-gradient(135deg, rgba(var(--am-blue-35-rgb), .5) 0%, rgba(var(--am-accent-27-rgb), .3) 100%);
            box-shadow: inset 3px 0 0 var(--am-blue-66);
        }
        :host-context(html.LIGHT) .hook-list-item:not(.hook-list-item--active):hover { background-color: rgba(var(--am-blue-35-rgb), .08); }
        :host-context(html.LIGHT) .hook-list-item--active {
            background-color: var(--am-slate-92);
            background-image: linear-gradient(135deg, rgba(var(--am-blue-35-rgb), .18) 0%, rgba(var(--am-accent-27-rgb), .12) 100%);
            box-shadow: inset 3px 0 0 var(--am-blue-35);
        }
        .hook-actions { opacity: 0; transition: opacity 0.1s; }
        .hook-list-item:hover .hook-actions { opacity: 1; }
        .overflow-y-auto { overflow-y: auto; }
        /* The filter : a quiet search field on top of the list. */
        .hook-filter { position: relative; }
        .hook-filter > i { position: absolute; left: 9px; top: 50%; transform: translateY(-50%); font-size: 10px; color: var(--dlg-text-3); pointer-events: none; }
        .hook-filter > input { padding-left: 26px !important; }
        .hook-list-empty { display: flex; flex-direction: column; align-items: center; gap: 6px; padding: 22px 12px; text-align: center; font-size: 0.76rem; color: var(--dlg-text-3); }
        .hook-list-empty > i { font-size: 1rem; opacity: 0.6; }
    `],
})
export class HookViewerDialogC {
    @Input() modalId = 'hookViewerDialog';

    EFormMode = EFormMode;
    IPrePostHookProps = IPrePostHookProps;

    title = '';
    hookType: 'pre' | 'post' = 'pre';
    hooks: IApiHook[] = [];
    selectedHook: IApiHook | null = null;
    panelMode: PanelMode = 'view';
    activeTabIndex = 0;
    loading = { save: false };
    filterText = '';
    groupOptions: { label: string; value: string }[] = [];

    form: FormGroup;
    monacoEditor: MonacoEditorProxy;
    private pendingEditorValue: string | null = null;
    editorOptions: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: EMonacoLanguage.typescript,
        contextmenu: false,
    };

    private saveFn: (hooks: IApiHook[], changed: boolean) => Promise<void>;
    /** Hooks excluded by groupFilter — merged back before every save so they are never lost. */
    private excludedHooks: IApiHook[] = [];
    private editSnapshot: { name: string; isActive: boolean; runOnNativeProcess: boolean; hookCode: string; groupNames: string[] } | null = null;

    constructor(
        private cd: ChangeDetectorRef,
        private fb: FormBuilder,
        private generalS: GeneralCS,
        private notificationS: NotificationCS,
        private confirmationService: ConfirmationService,
        private instanceS: InstanceS,
        private groupS: GroupS,
        public moveS: MoveS,
        private authCS: AuthCS<IUser>,
        private monacoS: MonacoCS,
    ) {
        this.createForm();
    }

    private createForm() {
        this.form = this.fb.group({
            [IPrePostHookProps.name]: [null, [Validators.required]],
            [IPrePostHookProps.isActive]: [true],
            [IPrePostHookProps.runOnNativeProcess]: [false],
            [IPrePostHookProps.groupNames]: [[]],
        });
    }

    showModal(payload: IHookViewerPayload) {
        this.title = payload.title;
        this.hookType = payload.hookType;
        const allHooks = payload.hooks || [];
        if (payload.groupFilter) {
            this.hooks = allHooks.filter(h => h.groupNames?.includes(payload.groupFilter));
            this.excludedHooks = allHooks.filter(h => !h.groupNames?.includes(payload.groupFilter));
        } else {
            this.hooks = allHooks;
            this.excludedHooks = [];
        }
        this.saveFn = payload.saveFn;
        this.selectedHook = null;
        this.panelMode = 'view';
        this.activeTabIndex = 0;
        this.filterText = '';
        if (this.hooks.length) this.openEdit(this.hooks[0]);
        $(`#${this.modalId}`).modal('show');
        this.cd.detectChanges();
        if (!this.hooks.length) this.openAdd();
        this.loadGroups();
    }

    private async loadGroups() {
        try {
            const res = await this.groupS.query<IGroup[]>({
                find: <IGroup_P>{
                    active: true,
                    user: <any>this.authCS.getUserId(),
                },
                select: { name: 1 },
            }).toPromise();
            this.groupOptions = ((res.data as IGroup[]) || []).map((g: IGroup) => ({
                label: g.name,
                value: g.name,
            }));
        } catch (e) {
            this.groupOptions = [];
        }
        this.cd.detectChanges();
    }

    get filteredHooks(): IApiHook[] {
        if (!this.filterText.trim()) return this.hooks;
        const lower = this.filterText.toLowerCase();
        return this.hooks.filter(h => (h.name || '').toLowerCase().includes(lower));
    }

    getOriginalIndex(hook: IApiHook): number {
        return this.hooks.indexOf(hook);
    }

    hideModal() {
        $(`#${this.modalId}`).modal('hide');
    }

    async selectHook(hook: IApiHook) {
        if (this.isEditing && this.selectedHook !== hook) {
            await this.save(true);
        }
        this.openEdit(hook);
    }

    async addHook() {
        if (this.isEditing) {
            await this.save(true);
        }
        this.openAdd();
    }

    async openAdd() {
        this.selectedHook = null;
        this.panelMode = 'add';
        this.activeTabIndex = 0;
        this.editSnapshot = null;
        this.pendingEditorValue = null;
        this.form.reset({
            [IPrePostHookProps.isActive]: true,
            [IPrePostHookProps.runOnNativeProcess]: false,
            [IPrePostHookProps.groupNames]: [],
        });
        this.form.enable();
        this.setEditorReadOnly(false);
        this.cd.detectChanges();
        try {
            const resp = <any>await this.instanceS.getDefaultContent(environment.BE_HOST_PORT, EAPICategory.HOOKS_CODE_JSON).toPromise();
            this.pendingEditorValue = resp.data || '';
        } catch (e) {
            this.pendingEditorValue = '';
        }
        if (this.monacoEditor) {
            this.monacoEditor.setValue(this.pendingEditorValue);
            this.pendingEditorValue = null;
        }
        // else editorGenerated() will pick it up when the editor emits
    }

    openEdit(hook: IApiHook) {
        this.selectedHook = hook;
        this.panelMode = 'edit';
        this.editSnapshot = {
            name: hook.name || '',
            isActive: !!hook.isActive,
            runOnNativeProcess: !!hook.runOnNativeProcess,
            hookCode: hook.hookCode || hook.hookCodeJS || '',
            groupNames: [...(hook.groupNames || [])],
        };
        this.form.reset();
        this.form.patchValue({
            [IPrePostHookProps.name]: hook.name,
            [IPrePostHookProps.isActive]: hook.isActive,
            [IPrePostHookProps.runOnNativeProcess]: hook.runOnNativeProcess,
            [IPrePostHookProps.groupNames]: hook.groupNames || [],
        });
        this.form.enable();
        this.setEditorReadOnly(false);
        setTimeout(() => {
            if (this.monacoEditor) this.monacoEditor.setValue(hook.hookCode || hook.hookCodeJS || '');
        }, 300);
        this.cd.detectChanges();
    }

    cancelEdit() {
        if (this.panelMode === 'add') {
            this.panelMode = 'view';
            this.selectedHook = this.hooks[0] || null;
            if (this.selectedHook) this.openEdit(this.selectedHook);
            else this.cd.detectChanges();
            return;
        }
        if (this.editSnapshot && this.selectedHook) {
            this.form.patchValue({
                [IPrePostHookProps.name]: this.editSnapshot.name,
                [IPrePostHookProps.isActive]: this.editSnapshot.isActive,
                [IPrePostHookProps.runOnNativeProcess]: this.editSnapshot.runOnNativeProcess,
                [IPrePostHookProps.groupNames]: this.editSnapshot.groupNames,
            });
            if (this.monacoEditor) this.monacoEditor.setValue(this.editSnapshot.hookCode);
        }
        this.cd.detectChanges();
    }

    async save(stayInEditMode = false) {
        if (this.form.invalid) return;
        const formValue = this.form.getRawValue();
        const code = this.monacoEditor ? this.monacoEditor.getValue() : '';

        const groupNames: string[] = formValue[IPrePostHookProps.groupNames] || [];

        let changed = true;
        if (this.panelMode === 'edit' && this.editSnapshot) {
            changed = formValue[IPrePostHookProps.name] !== this.editSnapshot.name
                || !!formValue[IPrePostHookProps.isActive] !== this.editSnapshot.isActive
                || !!formValue[IPrePostHookProps.runOnNativeProcess] !== this.editSnapshot.runOnNativeProcess
                || code !== this.editSnapshot.hookCode
                || !_.isEqual(groupNames, this.editSnapshot.groupNames);
        }

        this.loading.save = true;
        try {
            if (this.panelMode === 'add') {
                const newHook: IApiHook = {
                    _id: this.generalS.generateMongoObjectId(),
                    name: formValue[IPrePostHookProps.name],
                    isActive: !!formValue[IPrePostHookProps.isActive],
                    runOnNativeProcess: !!formValue[IPrePostHookProps.runOnNativeProcess],
                    hookCode: code,
                    hookType: this.hookType === 'pre' ? 'pre-hooks' : 'post-hooks',
                    groupNames: groupNames.length ? groupNames : undefined,
                };
                this.hooks.push(newHook);
                this.selectedHook = newHook;
            } else if (this.panelMode === 'edit' && this.selectedHook) {
                Object.assign(this.selectedHook, {
                    name: formValue[IPrePostHookProps.name],
                    isActive: !!formValue[IPrePostHookProps.isActive],
                    runOnNativeProcess: !!formValue[IPrePostHookProps.runOnNativeProcess],
                    hookCode: code,
                    groupNames: groupNames.length ? groupNames : undefined,
                });
                // update snapshot so subsequent saves without changes are also silent
                this.editSnapshot = {
                    name: formValue[IPrePostHookProps.name],
                    isActive: !!formValue[IPrePostHookProps.isActive],
                    runOnNativeProcess: !!formValue[IPrePostHookProps.runOnNativeProcess],
                    hookCode: code,
                    groupNames: [...groupNames],
                };
            }
            const wasAdd = this.panelMode === 'add';
            await this.saveFn([...this.hooks, ...this.excludedHooks], changed);
            if (wasAdd && this.selectedHook) {
                this.openEdit(this.selectedHook);
            }
        } catch (e) {
            // saveFn shows its own error
        }
        this.loading.save = false;
        this.cd.detectChanges();
    }

    confirmDelete(hook: IApiHook) {
        this.confirmationService.confirm({
            message: confirmMessage({
                tone: 'danger',
                question: `${cmAction('Delete')} ${cmTarget('hook', hook.name)}?`,
                warning: CM_NO_UNDO,
            }),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.deleteHook(hook);
            },
        });
    }

    async deleteHook(hook: IApiHook) {
        _.pull(this.hooks, hook);
        this.loading.save = true;
        try {
            await this.saveFn([...this.hooks, ...this.excludedHooks], true);
        } catch (e) { }
        this.loading.save = false;
        const next = this.hooks[0] || null;
        if (next) this.openEdit(next);
        else { this.selectedHook = null; this.panelMode = 'view'; this.cd.detectChanges(); }
    }

    async toggleActive(hook: IApiHook) {
        hook.isActive = !hook.isActive;
        this.loading.save = true;
        try {
            await this.saveFn([...this.hooks, ...this.excludedHooks], true);
        } catch (e) { }
        this.loading.save = false;
        this.cd.detectChanges();
    }

    async moveUp(event: Event, index: number) {
        this.moveS.moveUP(event, index, this.hooks, []);
        this.loading.save = true;
        try {
            await this.saveFn([...this.hooks, ...this.excludedHooks], true);
        } catch (e) { }
        this.loading.save = false;
        this.cd.detectChanges();
    }

    async moveDown(event: Event, index: number) {
        this.moveS.moveDown(event, index, this.hooks, []);
        this.loading.save = true;
        try {
            await this.saveFn([...this.hooks, ...this.excludedHooks], true);
        } catch (e) { }
        this.loading.save = false;
        this.cd.detectChanges();
    }

    async editorGenerated(editor: MonacoEditorProxy) {
        this.monacoEditor = editor;
        await this.monacoS.loadSchemaEditorSettings(environment.BE_HOST_PORT, this.authCS.getUserId(), null);
        const readOnly = this.panelMode === 'view';
        this.setEditorReadOnly(readOnly);
        if (this.pendingEditorValue !== null) {
            this.monacoEditor.setValue(this.pendingEditorValue);
            this.pendingEditorValue = null;
        } else if (this.selectedHook) {
            this.monacoEditor.setValue(this.selectedHook.hookCode || this.selectedHook.hookCodeJS || '');
        }
        // Ctrl/Cmd + S → save and notify browser
        // 2048 = KeyMod.CtrlCmd, 49 = KeyCode.KeyS
        this.monacoEditor.addAction({
            id: 'hook-save',
            label: 'Save Hook',
            keybindings: [2048 | 49],
            run: () => {
                this.save(true).then(() => {
                    window.dispatchEvent(new CustomEvent('hook-changed', { detail: { hookType: this.hookType } }));
                });
            },
        });
    }

    private setEditorReadOnly(readOnly: boolean) {
        this.editorOptions = {
            ...this.editorOptions,
            readOnly,
        };
        // update live instance if already created
        if (this.monacoEditor) this.monacoEditor.updateOptions({ readOnly });
    }

    get isEditing() { return this.panelMode === 'add' || this.panelMode === 'edit'; }
}
