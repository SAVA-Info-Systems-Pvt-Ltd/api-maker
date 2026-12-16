import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { NotificationCS } from '../../../../common/app/services/notification-c.s';
import { IAPIResponse, IQueryFormat } from '../../../assets/schema-types/types';
import { environment } from '../../../environments/environment';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { IDBMigration, IDBMigration_P, IDBMigration_S } from '../../interfaces/shared/models/IDBMigration';
import { IUser } from '../../interfaces/shared/models/IUser';
import { ISupportedAPI } from '../../interfaces/shared/pages/api-list/ISupportedAPI';
import { ConstantsS } from '../utils/constants.s';
import { BaseServiceS } from './base-service.s';
import * as _ from 'lodash';
import { UserS } from './user.s';

@Injectable({ providedIn: 'root' })
export class DatabasesMigrationS extends BaseServiceS {
    constructor(public http: HttpClient,
                public authCS: AuthCS<IUser>,
                public ns: NotificationCS,
                public cs: ConstantsS,
                public userS: UserS,
    ) {
        super(http, EModelApiPaths.DATABASE_MIGRATION);
    }

    getDbMigrationsScriptsAsAPI() {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<ISupportedAPI[]>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/db-migration-scripts-list-arr`, {});
    }

    async listOfRemainDataMigration(): Promise<IDBMigration[]> {
        try {
            const userObject = <any>this.authCS.gUser;
            const userDetails = <any>await this.userS.getUserInfo(userObject._id);
            userDetails.executedMigrationScripts = userDetails.executedMigrationScripts || {};
            // Get all dataMigration
            const queryDbMigration: IQueryFormat = {
                find: <IDBMigration_P>{
                    user: <any>this.authCS.getUserId(),
                    active: true,
                },
                select: <IDBMigration_S>{
                    name: 1,
                    label: 1,
                    active: 1,
                    user: 1,
                    order: 1,
                },
                sort: <IDBMigration_S>{ order: 1 },
            };
            const res = await this.query<any>(queryDbMigration).toPromise();
            if (res) {
                const migrationScripts: IDBMigration[] = res.data; // list of all migration
                for (const script of migrationScripts) script.isScriptExecutedCalculated = !!userDetails.executedMigrationScripts[script.name];
                return _.filter(migrationScripts, { isScriptExecutedCalculated: false });
            }
            return [];
        } catch (e) {
            console.log(e);
        }
        return [];
    }
}
