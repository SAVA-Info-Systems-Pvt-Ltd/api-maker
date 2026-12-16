import * as _ from 'lodash';
import { EBackendType } from '../app/enums/shared/EBackendType';
import { IAmSandboxSettings } from '../app/interfaces/shared/settings/IAmSandboxSettings';
import { EEnv, IAMSettings } from '../app/interfaces/shared/settings/IAMSettings';
import { EType } from '../assets/schema-types/types';

class SEnvUtils {
    /**
     * settings = package.json am object.
     *
     * It will try to find in below order
     * process args (ex: --am.port=48246 | --am__port=48246)
     * environment variables (ex: process.env['am.port'] | process.env['am__port'])
     * package.json settings obj.
     * name = it will start with am. or am__.
     * settings = It will be direct object of settings without am inside.
     */
    getSetting(settings: any, processArgs: any, name: string, type: EType) {
        const S = require('../../Settings').default;

        const nameWithDot = name.replace(/__/ig, '.');
        const __name = name.replace(/\./ig, '__');
        const amRemoved = nameWithDot.replace('am.', '');
        try {
            let value: string = processArgs[nameWithDot] || processArgs[nameWithDot.toUpperCase()] || processArgs[__name] || processArgs[__name.toUpperCase()]
                || process.env[nameWithDot] || process.env[nameWithDot.toUpperCase()] || process.env[__name] || process.env[__name.toUpperCase()]
                || (_.get(settings, amRemoved) || _.get(settings, amRemoved.toUpperCase()));
            value = typeof value === 'string' ? value.trim() : (value || '');
            if (_.isEmpty(settings)) return '';

            let returnValue;
            if (type) {
                if (type === EType.string) returnValue = (value).toString();
                else if (type === EType.number) returnValue = Number(value);
            } else {
                if (typeof value === 'string' && (value.trim().startsWith('[') || value.trim().startsWith('{'))) {
                    const json5 = require('json5');
                    returnValue = json5.parse(value);
                } else {
                    // try to convert to number
                    try {
                        const numVal = _.toNumber(value); // parseInt can convert '6I4CLryggyQiA9BgB5aE' to 6 so use lodash.
                        if (!isNaN(numVal) && numVal.toString().length === value.length) returnValue = numVal;
                        else returnValue = value;
                    } catch (e) {
                        returnValue = value;
                    }
                }
            }
            return returnValue;
        } catch (e) {
            S.logger.warn(`Unable to get setting ${__name} or ${nameWithDot}.`);
            S.logger.error(e);
            process.exit(1);
        }
    }

    /**
     * Do not call this function directly. Use value from S.am.
     * because all these environment variables are set in S.am
     * We can use this function only when we are accessing exact same value as we have in .env file
     * */
    getEnv(env: EEnv): any {
        return process.env[env];
    }

    getEnvWithType(env: EEnv, type: EType): any {
        if (type === EType.string) return process.env[env];
        else if (type === EType.number) return Number(process.env[env]);
        else if (type === EType.boolean) {
            const val = process.env[env];
            if (val && val.toString().toLowerCase() === 'true') return true;
            else return false;
        }
    }

    loadSettingsFromArgsAndEnvironmentVariables(argsParam: any, envs: any, am: IAMSettings | IAmSandboxSettings) {
        for (const env in envs) this.setValueInAM(env, am, envs);
        for (const arg in argsParam) this.setValueInAM(arg, am, argsParam);
    }

    private setValueInAM(keyName: string, am: IAMSettings | IAmSandboxSettings, argsParam: any) {
        const S = require('../../Settings').default;
        const DH = require('../../src/startup/DH').default;

        if (keyName.startsWith('am.') || keyName.startsWith('am__')) {
            const amRemoved = keyName.replace('am.', '').replace('am__', '');
            const nameWithDot = amRemoved.replace(/__/ig, '.');
            _.set(am, nameWithDot, this.getSetting(am, argsParam, keyName, null));
        } else {
            try {
                if (EEnv[keyName]) {
                    if (DH.global.BE_TYPE === EBackendType.AM) {
                        if (keyName === EEnv.BE_HOST_PORT) {
                            (<IAMSettings>am).BE_HOST_PORT = this.getSetting(am, argsParam, keyName, null);
                        } else if(keyName === EEnv.logFilePath) {
                            (<IAMSettings>am).logFilePath = this.getSetting(am, argsParam, keyName, null);
                        }
                    }
                }
            } catch (e) {
                S.logger.log(e);
                S.logger.error(`Invalid environment variable provided ${keyName}.`);
                process.exit(1);
            }
        }
    }
}

const temp = new SEnvUtils();
export default temp;
