import * as undici from 'undici/index.js';

export interface ITestGlobals {
    urlBase: string;
    token: string;
    method: undici.Dispatcher.HttpMethod;
}
