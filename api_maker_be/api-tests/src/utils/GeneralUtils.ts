import * as _ from 'lodash';
import { EBackendType } from '../app/enums/shared/EBackendType';
import { ISecret } from '../app/interfaces/shared/models/ISecret';
import { EEnv } from '../app/interfaces/shared/settings/IAMSettings';
import S from '../../Settings';
import { IBaseClass } from '../app/interfaces/shared/IBaseClass';
import { IInstance } from '../app/interfaces/shared/models/IInstance';
import { ISchema_P } from '../app/interfaces/shared/models/ISchema';
import { IInstanceProps } from '../assets/schema-types/InterfaceProps';
import CS from './CS';

class GeneralUtils implements IBaseClass {
    public isLoaded: boolean = true;

    convertStringToBoolean(str: any): boolean {
        if (!str) return false;
        if (_.isBoolean(str)) return str;
        else if (typeof str === CS.string) {
            if (str.length >= 6) return true;
            else {
                const trimStr = str.toLowerCase().trim();
                if (trimStr === CS.false || trimStr === CS.no || trimStr === CS.zero) return false;
                else return true;
            }
        } else return true;
    }

    public sleep(millis: number) {
        return new Promise<void>((resolve) => {
            setTimeout(resolve, millis);
        });
    }

    public printDiff(message: string, start: number, end: number) {
        const diff = end - start;
        S.logger.log(`${message} : ${diff > 1000 ? ((end - start) / 1000) + 's' : diff + 'ms'}`);
    }

    /**
     * The instances of the test run carry their secret (TestUtils.loadAllInstances), so it is not read from the database.
     */
    public async getConnectionStringFromInstance(instance: IInstance, propertyName: IInstanceProps) {
        if (instance?.connectionStringForTesting) {
            // sys.system.isValidConnectionString gives the username and password themselves, not secret paths.
            if (propertyName === IInstanceProps.username || propertyName === IInstanceProps.password) return instance[<any>propertyName];
            return instance.connectionStringForTesting;
        }

        const secret: Readonly<ISecret> = instance.secret;
        S.ML.m.GeneralUtils.setKeysParsedObjectInSecret(secret);

        const value = S.ML.m.GetValueFromSchema.main(<any><ISchema_P>{ properties: secret?.keysParsedObj || {} }, instance[<any>propertyName]) || '';
        if (!value) throw new Error(`${propertyName || ''} not found in instance '${instance.name || ''}'.`);
        else return value;
    }

    public setKeysParsedObjectInSecret(secret: ISecret) {
        if (secret && !secret?.keysParsedObj) {
            const dbSecret = S.ML.m.GeneralUtils.getDatabaseSecret();
            const keysStr = S.ML.m.EncryptionUtilsAM.getDecryptedStringAESConstant(secret.keys, dbSecret, false);
            if (!keysStr) throw new Error(`Unable to read secret data.`);
            (<ISecret>secret).keysParsedObj = JSON.parse(keysStr);
        }
    }

    /**
     * It will return secret to decrypt content sent by API Maker frontend.
     */
    public getCommunicationSecret() {
        return S.am.passCommunication;
    }

    public getCommunicationSecretAM() {
        return S.am.passCommunication;
    }

    public getDatabaseSecret() {
        return S.am.passDBEncryptDecrypt;
    }
}

const temp = new GeneralUtils();
export default temp;
