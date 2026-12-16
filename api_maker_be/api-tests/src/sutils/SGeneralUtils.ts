import * as _ from 'lodash';
import S from '../../Settings';
import { ISandboxRequest } from '../app/interfaces/ISandboxReq';
import { EHeader, IResponseError } from '../assets/schema-types/types';

class SGeneralUtils {
    public isLoaded: boolean = true;

    constructor() {
        // it is useful to convert exception error objects to json.
        // sometimes error objects has properties but they are not being converted while sending response to user.
        // eslint-disable-next-line no-extend-native
        Object.defineProperty(Error.prototype, 'toJSON', {
            value: function() {
                const alt = {};
                Object.getOwnPropertyNames(this).forEach(function(key) {
                    alt[key] = this[key];
                }, this);
                return alt;
            },
            configurable: true,
            writable: true,
        });
    }

    public cloneError(e, isFromArrayRecursive: boolean) {
        if (Array.isArray(e)) {
            const newErrorArr = [];
            for (const errItem of e) newErrorArr.push(this.cloneError(errItem, true));
            return newErrorArr;
        }
        if (typeof e === 'string') {
            e = new Error(e);
            e.stack = undefined;
            return e;
        }
        let err;
        if (e?.toJSON) err = e.toJSON();
        else {
            try {
                err = JSON.parse(JSON.stringify(e)); // do not use cloner.
                err.message = e.message || err.message; // do not make it like e.message || err.message
                if (!err.message) {
                    const stringVal = e.toString() || '';
                    if (stringVal === '[object Object]') { // that means user did throw full object. So stringify it and put it in message.
                        if (!isFromArrayRecursive) err.message = JSON.stringify(e);
                    } else err.message = stringVal.replace('VMError: ', '');
                }
            } catch (er) {
                if (typeof e === 'number' || typeof e === 'boolean') {
                    err = { message: e };
                } else if (e === null || typeof e === 'undefined') {
                    err = { message: e };
                } else {
                    err = new Error(e?.message || 'Unknown error.');
                    err.stack = undefined;
                }
            }
        }
        if (S.ML.m.SGeneralUtils.isEmpty(err) && e?.message) {
            err = new Error(e.message);
        }
        if (e?.stack) err.stack = e.stack;
        if (e?.code) err.code = e.code;

        const errResponse: IResponseError = <any>e;
        if (errResponse?.systemMessage) err.systemMessage = e.systemMessage;
        if (errResponse?.field) err.field = e.field;

        return err;
    }

    /**
     * No need to take all request headers because we don't want to take below headers so just take only authorization headers.
     * EHeader.CONTENT_TYPE_RESPONSE
     * EHeader.CODE_HASH
     * EHeader.GET_ENCRYPTED_DATA
     * EHeader.RESPONSE_CASE
     * EHeader.RESPONSE_OBJECT_TYPE
     */
    public getHeadersForSysGlobal(req: ISandboxRequest, overrideHeaders?: any) {
        // delete headers[EHeader.CODE_HASH]; // no need to send further.
        // delete headers['content-length']; // it is must

        const headers = {};
        if (req?.headers?.[EHeader.ORIGIN]) headers[EHeader.ORIGIN] = req?.headers?.[EHeader.ORIGIN];

        if (req?.headers?.[EHeader.AUTHORIZATION]) headers[EHeader.AUTHORIZATION] = req?.headers?.[EHeader.AUTHORIZATION];
        if (req?.headers?.[EHeader.AUTHORIZATION_AM]) headers[EHeader.AUTHORIZATION_AM] = req?.headers?.[EHeader.AUTHORIZATION_AM];
        if (req?.headers?.[EHeader.AUTHORIZATION_AM_USER]) headers[EHeader.AUTHORIZATION_AM_USER] = req?.headers?.[EHeader.AUTHORIZATION_AM_USER];
        if (req?.headers?.[EHeader.AUTHORIZATION_AWS]) headers[EHeader.AUTHORIZATION_AWS] = req?.headers?.[EHeader.AUTHORIZATION_AWS];
        if (req?.headers?.[EHeader.AUTHORIZATION_GOOGLE]) headers[EHeader.AUTHORIZATION_GOOGLE] = req?.headers?.[EHeader.AUTHORIZATION_GOOGLE];
        if (req?.headers?.[EHeader.AUTHORIZATION_AZURE]) headers[EHeader.AUTHORIZATION_AZURE] = req?.headers?.[EHeader.AUTHORIZATION_AZURE];
        if (req?.headers?.[EHeader.AUTHORIZATION_CUSTOM]) headers[EHeader.AUTHORIZATION_CUSTOM] = req?.headers?.[EHeader.AUTHORIZATION_CUSTOM];
        if (req?.headers?.[EHeader.RUN_IN_SANDBOX]) headers[EHeader.RUN_IN_SANDBOX] = req?.headers?.[EHeader.RUN_IN_SANDBOX];
        if (req?.headers?.[EHeader.SANDBOX_TIMEOUT]) headers[EHeader.SANDBOX_TIMEOUT] = req?.headers?.[EHeader.SANDBOX_TIMEOUT]; // so, we can apply some timeout on pre/post hooks.
        headers[EHeader.NO_COMPRESSION_STD] = 'true'; // so response will not be compressed
        headers[EHeader.ACCEPT_ENCODING] = 'initial'; // sandbox fastify server is not supporting compression still we don't want it to compress.

        // so we can have same request ID for pre/post hooks and other internal calls.
        if (req?.requestId) headers[EHeader.AM_REQUEST_ID] = req.requestId;
        if (req?.headers?.[EHeader.AM_REQUEST_ID]) headers[EHeader.AM_REQUEST_ID] = req?.headers?.[EHeader.AM_REQUEST_ID];
        if (req?.headers?.[EHeader.AM_CODE_EXEC_ID]) headers[EHeader.AM_CODE_EXEC_ID] = req?.headers?.[EHeader.AM_CODE_EXEC_ID];

        Object.assign(headers, overrideHeaders || {});

        for (const key in headers) headers[key] = (headers[key] || '').toString();
        return headers;
    }

    public async handleError(e) { // if we directly log this e, console.log gives cyclic error and logger works but it prints very huge logs.
        if (Array.isArray(e)) throw e;
        else {
            if (e?.response?.data?.errors) throw e.response.data.errors;
            else throw S.ML.m.SGeneralUtils.cloneError(e, false);
        }
    };

    /**
     * decrypt code = It will just decrypt string and return plain string.
     */
    dc(input: string) {
        const CryptoJS = require('crypto-js'); // Do not mangle this name, otherwise webpack will not be able to mangle it.
        const _0x261f = ['\x55\x74\x66\x38'];
        const enc = _0x261f[0];
        const enc2 = CryptoJS.enc[enc];

        const _0xe5ef = ['\x55\x32\x46\x73\x64\x47\x56\x6B\x58\x31\x38\x78\x71\x77\x67\x33\x57\x68\x6B\x66\x58\x34\x32\x31\x6B\x4D\x31\x65\x70\x64\x57\x32\x7A\x52\x31\x5A\x67\x42\x74\x47\x6D\x73\x66\x66\x58\x65\x69\x46\x58\x51\x73\x35\x38\x59\x39\x69\x70\x4A\x55\x35\x4C\x57\x4D\x30\x77\x72\x79\x6B\x61\x48\x47\x77\x70\x49\x6A\x38\x46\x32\x4C\x68\x55\x76\x32\x64\x46\x41\x3D\x3D'];
        const s = _0xe5ef[0];

        const _0xa560 = ['\x41\x45\x53'];
        const obj = _0xa560[0];
        const _0xa7e8 = ['\x64\x65\x63\x72\x79\x70\x74'];
        const fun = _0xa7e8[0];
        return CryptoJS[obj][fun](input, s).toString(enc2);
    }

    public isEmpty(value) {
        if (typeof value === 'undefined' || value === null || value === '') return true;
        else if (Array.isArray(value) && !value.length) return true;
        else return _.isEmpty(value);
    }
}

const temp = new SGeneralUtils();
export default temp;
