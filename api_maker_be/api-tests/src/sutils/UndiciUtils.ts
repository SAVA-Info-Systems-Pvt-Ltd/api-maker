import * as stream from 'stream';
// 'undici/index.js' instead of 'undici' : Bun replaces the bare specifier with its own partial undici (built on fetch,
// no connection Client semantics, and it rejects the GET requests carrying an empty body sent below). The file path
// reaches the installed package on both runtimes; it is the same file Node resolves 'undici' to.
import * as undici from 'undici/index.js';
import { request } from 'undici/index.js';
import { URLSearchParams } from 'url';
import S from '../../Settings';
import { EValidationDataType } from '../app/enums/EValidationDataType';
import { ISandboxOutput, ISandboxRequest } from '../app/interfaces/ISandboxReq';
import { EContentType, EHeader, IAPIResponse } from '../assets/schema-types/types';

class UndiciUtils {
    DEFAULT_UNDICI_TIMEOUT = 10 * 60 * 1000; // it is in milliseconds

    public getHeadersForUndici(req: ISandboxRequest, overrideHeaders?: any, sendOnlyObjects?: boolean) {
        const undiciHeaders: any = S.ML.m.SGeneralUtils.getHeadersForSysGlobal(req, overrideHeaders);

        // if timeout is not set, we will keep long timeout. So, testing APIs and internal Sys Global APIs can use it.
        // A caller which names it null sends none : the server then gives the code the time its API names
        // (customApiTimeoutInSeconds, 19_CUSTOM_APIS 58 and 61), which a header of the request would beat.
        if (overrideHeaders && overrideHeaders[EHeader.SANDBOX_TIMEOUT] === null) delete undiciHeaders[EHeader.SANDBOX_TIMEOUT];
        else if (!undiciHeaders[EHeader.SANDBOX_TIMEOUT]) undiciHeaders[EHeader.SANDBOX_TIMEOUT] = this.DEFAULT_UNDICI_TIMEOUT;
        if (!undiciHeaders[EHeader.CONTENT_TYPE]) undiciHeaders[EHeader.CONTENT_TYPE] = EContentType.JSON; // it is required otherwise sandbox /get-common-types-from-be API will break
        if (sendOnlyObjects) undiciHeaders[EHeader.SEND_ONLY_OBJECTS] = 'true';
        delete undiciHeaders.connection;
        return undiciHeaders;
    }

    public async getJSONFromUndiciResponse(resp: undici.Dispatcher.ResponseData) {
        let respText = '';
        await new Promise((resolve, reject) => {
            resp.body.setEncoding('utf8');
            resp.body.on('data', (chunk) => {
                respText += chunk;
            });
            const cleanupFun = stream.finished(resp.body, () => {
                resolve(null);
                cleanupFun();
            });
        });
        let returnValue;
        try {
            returnValue = JSON.parse(respText || '{}');
        } catch (e) {
            returnValue = respText;
        }
        return returnValue;
    }

    /**
     * validationType, validateData, iterateArrayInValidation : the backend validates data with them before sending it.
     * The tests send their data as it is (invalid data included), so the test project has no such validation.
     */
    public async hitCommonUndiciApi(method: undici.Dispatcher.HttpMethod, fullUrl: string, headers, validationType: EValidationDataType, validateData, body, queryParams, timeout: number, getOriginalUndiciResp: boolean, iterateArrayInValidation: boolean): Promise<any> {
        try {
            if (validationType) throw new Error(`Validation of '${validationType}' data is not part of the test project.`);
            const fullUrlWithQueryParams = this.getQueryParamsForUndici(queryParams, fullUrl);
            const requestOptions: undici.Dispatcher.RequestOptions = <any><Partial<undici.Dispatcher.RequestOptions>>{
                method,
                headers,
            };
            if (body) requestOptions.body = JSON.stringify(body);
            else requestOptions.body = '{}'; // If empty body is not passed, GET API throws error.
            if (typeof timeout !== 'undefined') requestOptions.headersTimeout = requestOptions.bodyTimeout = timeout;
            else requestOptions.headersTimeout = requestOptions.bodyTimeout = this.DEFAULT_UNDICI_TIMEOUT;

            // S.logger.log(`${requestOptions.method}: Timeout ${requestOptions.headersTimeout}: ${fullUrl}`);
            const resp: undici.Dispatcher.ResponseData = await request(fullUrlWithQueryParams, requestOptions);
            const returnValue: IAPIResponse<ISandboxOutput> = <any>await S.ML.m.UndiciUtils.getJSONFromUndiciResponse(resp);
            if (getOriginalUndiciResp) {
                resp.body = <any>returnValue;
                return resp;
            } else {
                if (returnValue.errors) throw returnValue.errors;
                else if ((<any>returnValue).error) throw (<any>returnValue).error;
                else return returnValue;
            }
        } catch (e) {
            if (!fullUrl.endsWith('/am-cloud/license/validate')
                && !fullUrl.endsWith('/ping')
            ) { // /am-cloud/license/validate = can not get it from decrypted string. because it is used in sandbox.
                S.logger.log(`API Failed URL : ${fullUrl}`);
            }
            await S.ML.m.SGeneralUtils.handleError(e);
        }
    }

    private getQueryParamsForUndici(queryParams: any, path: string) {
        if (!S.ML.m.SGeneralUtils.isEmpty(queryParams)) {
            const newQueryParams = this.stringifyObjectsForQueryParams(queryParams);
            path = `${path}?${new URLSearchParams(newQueryParams).toString()}`;
        }
        return path;
    }

    public stringifyObjectsForQueryParams(queryParams: any) {
        const newQueryParams = {};
        for (const key in queryParams) {
            if (typeof queryParams[key] === 'object') newQueryParams[key] = JSON.stringify(queryParams[key]);
            else newQueryParams[key] = queryParams[key];
        }
        return newQueryParams;
    }
}

const temp = new UndiciUtils();
export default temp;
