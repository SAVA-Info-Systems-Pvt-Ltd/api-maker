import { NgFor, NgIf } from '@angular/common';
import { ChangeDetectorRef, Component } from '@angular/core';
import { environment } from 'src/environments/environment';
import { AuthCS } from '../../../../../common/app/services/auth-c.s';
import { IUser } from '../../../interfaces/shared/models/IUser';
import { TourEngineS } from './tour-engine.s';
import { ITourApiPassword } from './tour-types';

/** Lines of a terminal. */
interface ITourTerminal {
    title: string;
    code: string;
}

/** The key of the Default secret a new account reads the password of the API user `default` from. */
const PASSWORD_PATH = 'common.apiUserPasswords.default';

/**
 * The lines which call a table from a terminal, ready to copy, with the address of this server and the table of the pick.
 * The password stays out : the person reads it in the Default secret. The card says whether it is set there.
 */
@Component({
    selector: 'app-tour-curl-card',
    standalone: true,
    imports: [NgIf, NgFor],
    templateUrl: './tour-curl-card.c.html',
    styleUrls: ['./tour-curl-card.c.scss'],
})
export class TourCurlCardC {
    copied = -1;

    constructor(private engine: TourEngineS, private authCS: AuthCS<IUser>, private cd: ChangeDetectorRef) {
    }

    /** The password of the API user `default`, as the server sees it : none when the facts are not read yet. */
    get password(): ITourApiPassword | undefined {
        return this.engine.facts?.apiPassword;
    }

    /** The key of the Default secret which holds the password. */
    get passwordPath(): string {
        return this.password?.path || PASSWORD_PATH;
    }

    get lines(): ITourTerminal[] {
        const server = environment.BE_HOST_PORT;
        const path = this.authCS.getUserPath();
        const { instance, database, table } = this.engine.pick || {};
        return [{
            title: 'Get a token',
            code: `curl -s -X POST "${server}/api/system-api/${path}/token" -H "Content-Type: application/json" -d '{ "u": "default", "p": "YOUR_PASSWORD" }'`,
        }, {
            title: 'Keep it',
            code: 'TOKEN=paste_the_token_here',
        }, {
            title: `Read ${table || 'your table'}`,
            code: `curl -s "${server}/api/schema/${path}/${instance}/${database}/${table}" -H "x-am-authorization: $TOKEN"`,
        }];
    }

    async copy(at: number): Promise<void> {
        try {
            await navigator.clipboard.writeText(this.lines[at].code);
            this.copied = at;
            setTimeout(() => {
                this.copied = -1;
                this.cd.markForCheck();
            }, 1600);
        } catch (e) {
            console.log(e);
        }
    }

    trackByTitle(_: number, line: ITourTerminal): string {
        return line.title;
    }
}
