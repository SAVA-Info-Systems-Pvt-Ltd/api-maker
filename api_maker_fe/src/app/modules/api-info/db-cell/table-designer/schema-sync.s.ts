import { Injectable } from '@angular/core';
import { AuthCS } from 'common/app/services/auth-c.s';
import { ISchema } from 'src/app/interfaces/shared/models/ISchema';
import { IUser } from 'src/app/interfaces/shared/models/IUser';
import { SchemaS } from 'src/app/services/models/schema.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { ISchemaSyncAnswer } from './table-designer-model';

/** What happens to the schema of API Maker of a table once the table changed : asked, done, or left. */
export type TSchemaSyncChoice = 'ask' | 'auto' | 'never';

const CHOICE_KEY = 'am-table-designer:schema-sync';

/**
 * The schemas of API Maker which follow their tables : the code the server changed (`sync-schema`) saved as the person
 * saves a schema, and what the person chose to happen after a table changes.
 */
@Injectable({ providedIn: 'root' })
export class SchemaSyncS {
    constructor(
        private schemaS: SchemaS,
        private authCS: AuthCS<IUser>,
        private eventCenterS: EventCenterS,
    ) {
    }

    /** What the person chose : asked each time unless they said otherwise. */
    get choice(): TSchemaSyncChoice {
        try {
            const kept = localStorage.getItem(CHOICE_KEY);
            return kept === 'auto' || kept === 'never' ? kept : 'ask';
        } catch (_e) {
            return 'ask';
        }
    }

    set choice(choice: TSchemaSyncChoice) {
        try {
            if (choice === 'ask') localStorage.removeItem(CHOICE_KEY);
            else localStorage.setItem(CHOICE_KEY, choice);
        } catch (_e) {
            // A browser which keeps nothing asks each time.
        }
    }

    /** Saves the code of a schema : the schema there is, renamed with its table, or a new one. The server runs the
     * code and keeps what it exports, as for a schema saved by hand. */
    async save(instanceName: string, databaseName: string, answer: ISchemaSyncAnswer, code: string) {
        const body: Partial<ISchema> = <any>{
            instanceName,
            databaseName,
            collectionName: answer.collectionName,
            propertiesCode: code,
            user: this.authCS.getUserId(),
        };
        const res = answer.schemaId
            ? await this.schemaS.put<ISchema>(answer.schemaId, body).toPromise()
            : await this.schemaS.post<ISchema>(<ISchema>body).toPromise();
        this.eventCenterS.schemaSaved.next(true);
        return res;
    }

    /** Removes schemas : what the schemas of a table take along (settings, hooks) goes with them. */
    async remove(ids: string[]) {
        let removed = 0;
        for (const id of ids) {
            const res = await this.schemaS.permanentDelete<ISchema>(id).toPromise();
            if (res?.success) removed += 1;
        }
        if (removed) this.eventCenterS.schemaSaved.next(true);
        return removed;
    }
}
