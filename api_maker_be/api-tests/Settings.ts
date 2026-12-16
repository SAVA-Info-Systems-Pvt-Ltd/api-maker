import * as fs from 'fs';
import * as _ from 'lodash';
import * as path from 'path';
import ArgsParser from './algorithms/ArgsParser';
import ModuleLoader from './ModuleLoader';
import { IBaseClass } from './src/app/interfaces/shared/IBaseClass';
import { EEnv, IAMSettings } from './src/app/interfaces/shared/settings/IAMSettings';

const args = ArgsParser.main(process.argv); // to pass JSON array do it like : --am.fe.host=["http://127.1.1.1:1111","http://127.1.1.1:2222"]

const colors = require('colors');
const loggerSettings = {
    format: '{{timestamp}} {{path}}      {{message}}',
    dateformat: 'dd-mm-yyyy HH:MM:ss', // https://blog.stevenlevithan.com/archives/date-time-format // 'dd-mm-yyyy HH:MM:ss l'
    preprocess: function(data) {
        data.path = _.padEnd(`${data.file}:${data.line}`, 30);
    },
    filters: <any>{
        log: colors.white,
        trace: colors.magenta,
        debug: colors.blue,
        info: colors.green,
        warn: colors.yellow,
        error: [colors.red, colors.bold],
    },
    inspectOpt: {
        showHidden: false, // the object's non-enumerable properties will be shown too
        depth: 13, // tells inspect how many times to recurse while formatting the object. This is useful for inspecting large complicated objects. Defaults to 2. To make it recurse indefinitely pass null.
    },
};
const logger = require('tracer').colorConsole(loggerSettings);

class Settings implements IBaseClass {
    public isLoaded: boolean = true;
    public ML: typeof ModuleLoader;
    public logger = logger;
    public accessToken?: string = '';
    args: any = args;

    setML(ML: any) {
        this.ML = ML;
    }

    /**
     * filePath = give file path from main folder.
     */
    resolveJson(filePath: string): any {
        return JSON.parse(fs.readFileSync(path.resolve(__dirname, filePath), 'utf8'));
    }

    /**
     * filePath = give file path from main folder.
     */
    resolveJson5(filePath: string): any {
        const JSON5 = require('json5');
        return JSON5.parse(fs.readFileSync(path.resolve(__dirname, filePath), 'utf8'));
    }

    /**
     * @param filePath = give file path from main folder.
     */
    async resolveFile(filePath: string | string[]): Promise<string> {
        const filePaths: string[] = Array.isArray(filePath) ? filePath : [filePath];
        return await fs.promises.readFile(path.resolve(__dirname, ...filePaths), 'utf8');
    }

    /**
     * The settings of the server under test : the "am" block of package.json. Arguments (--am.port=48247) and
     * environment variables (am__port=48247) override them.
     */
    am = <IAMSettings>{};

    setAm(packageJSON: any) {
        const SEnvUtils = require('./src/sutils/SEnvUtils').default;

        this.am = packageJSON.am;
        SEnvUtils.loadSettingsFromArgsAndEnvironmentVariables(this.args, process.env, this.am);
        this.accessToken = this.args[EEnv.ACCESS_TOKEN] || process.env[EEnv.ACCESS_TOKEN] || '';
    }
}

const temp = new Settings();
export default temp;
