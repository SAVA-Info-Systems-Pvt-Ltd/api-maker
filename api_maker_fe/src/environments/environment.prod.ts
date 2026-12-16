// @ts-ignore
import { EApiPaths } from '../assets/schema-types/types';

export const environment = {
    production: true,
    BE_HOST_PORT: '____BE_HOST_PORT____',
    DOCS_HOST_PORT: 'https://docs.apimaker.dev/v4',
    VERSION: '____VERSION____', // in production, it will be populated automatically from version.

    get BE_HOST_PORT_SITES() {
        return this.BE_HOST_PORT + `${EApiPaths.API}${EApiPaths.SITES}`;
    },

    /** The web sockets are on the address of the APIs : `ws://` for `http://`, `wss://` for `https://`. */
    get WS_HOST_PORT() {
        return this.BE_HOST_PORT.replace(/^http(s?):\/\//, 'ws$1://');
    },
};
