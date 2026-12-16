// This file can be replaced during build by using the `fileReplacements` array.
// `ng build --prod` replaces `environment.ts` with `environment.prod.ts`.
// The list of file replacements can be found in `angular.json`.

import { EApiPaths } from '../assets/schema-types/types';
import 'zone.js/plugins/zone-error'; // Included with Angular CLI.

export const environment = {
    production: false,
    BE_HOST_PORT: 'http://localhost:48247', // http://server1.apimaker.dev', // 'http://localhost:80', 'http://localhost:48247'
    DOCS_HOST_PORT: 'https://docs.apimaker.dev/v4', // http://localhost:8000/v1
    VERSION: 'v1.0.0',

    get BE_HOST_PORT_SITES() {
        return this.BE_HOST_PORT + `${EApiPaths.API}${EApiPaths.SITES}`;
    },

    /** The web sockets are on the address of the APIs : `ws://` for `http://`, `wss://` for `https://`. */
    get WS_HOST_PORT() {
        return this.BE_HOST_PORT.replace(/^http(s?):\/\//, 'ws$1://');
    },
};

/*
 * For easier debugging in development mode, you can import the following file
 * to ignore zone related error stack frames such as `zone.run`, `zoneDelegate.invokeTask`.
 *
 * This import should be commented out in production mode because it will have a negative impact
 * on performance if an error is thrown.
 */
// import 'zone.js/plugins/zone-error';  // Included with Angular CLI.
