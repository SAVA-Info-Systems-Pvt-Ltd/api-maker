import { Component, Input } from '@angular/core';
import { IServerSetting } from '../../../../interfaces/shared/models/IServerConfiguration';
import { NotificationCS } from '../../../../../../common/app/services/notification-c.s';
import { ORIGINS, ServerSettings } from '../server-settings';

/**
 * One setting of the `am` block on the page Deployment settings : its label (its help shows when the pointer is on it),
 * its value, and what the servers run with.
 */
@Component({
    selector: 'app-dep-setting-row',
    templateUrl: './setting-row.c.html',
})
export class SettingRowC {
    readonly ORIGINS = ORIGINS;

    @Input() setting: IServerSetting;
    @Input() cfg: ServerSettings;
    /** The time zones of the dropdown of a time zone. */
    @Input() timeZones: { id: string; name: string }[] = [];

    constructor(private ns: NotificationCS) {
    }

    get id() {
        return 'dep-' + this.setting.path.replace(/\./g, '-');
    }

    get revealed() {
        return this.cfg.revealed.has(this.setting.path);
    }

    async copy(text: string) {
        try {
            await navigator.clipboard.writeText(text);
            this.ns.showSuccess('Copied to the clipboard.');
        } catch {
            this.ns.showError('The clipboard could not be written.');
        }
    }
}
