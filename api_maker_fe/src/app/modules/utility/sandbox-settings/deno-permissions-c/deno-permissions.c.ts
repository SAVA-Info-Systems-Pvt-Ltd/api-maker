import { Component, EventEmitter, Input, Output } from '@angular/core';
import { ISandboxPermissionInfo, ISandboxPermissions } from '../../../../interfaces/shared/models/ISandbox';
import { cleanPermissions, entriesOf, isSaid, stateOf, TPermissionsOf, TPermissionState, withState } from '../sandbox-permissions';

/** What each answer to a permission means, in a few words : everything, nothing. */
const WORDS: { [name: string]: [string, string] } = {
    net: ['Any host', 'No host : only 127.0.0.1'],
    read: ['Every file of the sandbox', 'Its own files, and /tmp'],
    write: ['Every file of the sandbox', 'Only /tmp'],
    env: ['Every variable of the sandbox', 'Only the ones it was given'],
    run: ['Every program of the image', 'No other program'],
    ffi: ['Every library of the image', 'No native library'],
    sys: ['Its host name, processors, memory…', 'Nothing'],
    import: ['Any https:// address', 'Only packages of npm and JSR'],
};

/**
 * What code on Deno may do : a row for each permission of Deno (`--allow-net`, `--allow-read`…), allowed whole, for a list,
 * or not at all. A permission nobody said anything of stays as it is where the code runs, and is said as the default.
 */
@Component({
    selector: 'app-deno-permissions-c',
    templateUrl: './deno-permissions.c.html',
    styleUrls: ['./deno-permissions.c.scss'],
})
export class DenoPermissionsC {
    /** The permissions the backend offers, in the order of their rows. */
    @Input() offered: ISandboxPermissionInfo[] = [];
    /** Whose they are : custom code may do everything when nothing is said, an Edge Function what it may on Supabase. */
    @Input() of: TPermissionsOf = 'code';
    @Input() permissions: ISandboxPermissions = {};
    @Output() permissionsChange = new EventEmitter<ISandboxPermissions>();

    readonly states: { key: TPermissionState; label: string }[] = [
        { key: 'all', label: 'All' },
        { key: 'some', label: 'Only' },
        { key: 'none', label: 'None' },
    ];

    /** The lists as they are typed : a comma just typed stays where it is. */
    private typed: { [name: string]: string } = {};

    stateOf(info: ISandboxPermissionInfo): TPermissionState {
        return stateOf(this.permissions, info, this.of);
    }

    isSaid(info: ISandboxPermissionInfo): boolean {
        return isSaid(this.permissions, info.name);
    }

    /** Whether anything is said : there is something to give back. */
    get anySaid(): boolean {
        return !!cleanPermissions(this.permissions);
    }

    /** What a list holds, as a person writes it. */
    textOf(info: ISandboxPermissionInfo): string {
        const said = this.permissions?.[info.name];
        const listed = Array.isArray(said) ? said : [];
        const typed = this.typed[info.name];
        // What was typed stays while it says the same : other settings were read since, or not.
        return typed !== undefined && entriesOf(typed).join() === listed.join() ? typed : listed.join(', ');
    }

    said(info: ISandboxPermissionInfo): string {
        const words = WORDS[info.name] || ['Everything', 'Nothing'];
        return this.stateOf(info) === 'all' ? words[0] : words[1];
    }

    choose(info: ISandboxPermissionInfo, state: TPermissionState) {
        if (state === this.stateOf(info)) return;
        this.say(withState(this.permissions, info, this.of, state, entriesOf(this.typed[info.name])));
    }

    type(info: ISandboxPermissionInfo, text: string) {
        this.typed[info.name] = text;
        this.say(withState(this.permissions, info, this.of, 'some', entriesOf(text)));
    }

    /** Every permission is the default again. */
    reset() {
        this.typed = {};
        this.say({});
    }

    private say(permissions: ISandboxPermissions) {
        this.permissions = permissions;
        this.permissionsChange.emit(permissions);
    }

    trackByName(index: number, info: ISandboxPermissionInfo) {
        return info.name;
    }
}
