import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import * as _ from 'lodash';
import { Subject } from 'rxjs';
import { EAPIAccessType, EApiPaths, EApiRequestBodyType, EContentType, EHeader, ERequestMethod, ESupportedAPIParamType, IAPIResponse, ISupportedAPIParam } from '../../assets/schema-types/types';
import { EParamKeys } from '../enums/EParamKeys';
import { EAPICategory } from '../enums/shared/EAPICategory';
import { EModelApiPaths } from '../enums/shared/EAPIId';
import { IApiUser } from '../interfaces/shared/models/IApiUser';
import { IApiVersion } from '../interfaces/shared/models/IApiVersion';
import { IUser } from '../interfaces/shared/models/IUser';
import { IAPIListTab } from '../interfaces/shared/pages/api-list/IAPIListTab';
import { ICodeHash } from '../interfaces/shared/pages/api-list/ICodeHash';
import { AuthCS } from './auth-c.s';
import { FEStoreCS } from './fe-store-c.s';
import { GeneralCS } from './general-c.s';
import { MonacoCS } from './monaco-c.s';
import { NotificationCS } from './notification-c.s';
import { PanelCallsCS } from './panel-calls-c.s';
import { SecureChannelCS } from './secure-channel-c.s';
import { EBackendType } from '../enums/shared/EBackendType';

declare let axios: any;
declare let moment: any;

/** The language of a code editor for the language code is written in (`codeLanguage`). */
const EDITOR_LANGUAGES: { [codeLanguage: string]: string } = {
    typescript: 'typescript',
    javascript: 'javascript',
};

@Injectable({ providedIn: 'root' })
export class ApiCS {
    loadInstanceApisSubject = new Subject();
    // it is used in store and user both sides, so do not inject other services. Try to make it independent.
    lastError: Error;
    isSchemaSaveUpdateMode: boolean;
    apiSelectedId: string;

    constructor(
        private http: HttpClient,
        private generalCS: GeneralCS,
        private feStoreCS: FEStoreCS,
        private authCS: AuthCS<IUser>,
        private ns: NotificationCS,
        private monacoCS: MonacoCS,
        private secureChannel: SecureChannelCS,
        private panelCalls: PanelCallsCS,
    ) {
    }

    async callApiAxios(startObj, tab: IAPIListTab, cancelToken: string, codeHash: ICodeHash, gUser: IUser, hostAndPort: string) {
        let returnValue;
        try {
            let responseType;
            for (const header of tab.api?.headers || []) {
                if (header.name.toString().toLowerCase() === EHeader.CONTENT_TYPE_RESPONSE && header.value) {
                    responseType = header.value === EContentType.OCTET_STREAM ? 'blob' : 'text';
                }
            }

            const url = this.getURlFromTab(tab, gUser, hostAndPort);
            const headers = this.getRequestHeaders(tab, codeHash);
            Object.assign(headers, await this.getTokenForHeaders(hostAndPort, headers));
            const queryParams = this.getQueryParams(tab);
            if (tab.api.isHavingBody) {
                if (tab.api.requestBodyType === EApiRequestBodyType.JSON) {
                    if (tab.editorBody) tab.api.reqBody = tab.editorBody.getValue() || '{}'; // it should be always string.
                    else tab.api.reqBody = '{}';
                } else if (tab.api.requestBodyType === EApiRequestBodyType.FORM_DATA) {
                    tab.api.reqBody = <any>this.getFormData(tab);
                }
            }

            const options = {
                method: this.getRequestMethod(tab),
                url,
                cancelToken,
                headers,
                responseType,
                data: tab.api.reqBody,
                timeout: 1000 * 60 * 60 * 24 * 365,
                params: queryParams,
                xsrfCookieName: 'XSRF-TOKEN',
                xsrfHeaderName: 'X-XSRF-TOKEN',
            };

            startObj.start = moment();
            // send the request : inside the encrypted channel of the panel for its backend, answered as axios answers.
            if (this.secureChannel.isBackendUrl(url)) {
                returnValue = await this.secureChannel.axios(options);
                this.noteCall(options, returnValue);
            } else returnValue = await axios(options);
        } catch (e) {
            if (e.isAxiosError) returnValue = e.response;
            else returnValue = e;
        }
        return returnValue;
    }

    /** Tells who waits for a call of the panel (a step of the product tour) that this one worked. */
    private noteCall(options: any, answer: any): void {
        if (!this.panelCalls?.listening || !(answer?.status >= 200 && answer?.status < 300) || answer?.data?.success === false) return;
        const query = options.params ? `?${new URLSearchParams(options.params)}` : '';
        this.panelCalls.called.next({
            method: String(options.method || 'GET').toUpperCase(),
            url: `${options.url}${query}`,
        });
    }

    async getTokenForHeaders(hostAndPort: string, headers: any) {
        const headerObjToSend: IApiUser = <any>{};
        if (headers[EHeader.AUTHORIZATION_AM]) headerObjToSend[<any>EHeader.AUTHORIZATION_AM] = headers[EHeader.AUTHORIZATION_AM];
        if (headers[EHeader.AUTHORIZATION_AM_USER]) headerObjToSend[<any>EHeader.AUTHORIZATION_AM_USER] = headers[EHeader.AUTHORIZATION_AM_USER];

        // if it is empty string, we will put testing header there
        if (typeof headers[EHeader.AUTHORIZATION_AWS] !== 'undefined') headerObjToSend[<any>EHeader.AUTHORIZATION_AWS] = headers[EHeader.AUTHORIZATION_AWS] || '__TOKEN_FROM_TEST_DATA__';
        if (typeof headers[EHeader.AUTHORIZATION_GOOGLE] !== 'undefined') headerObjToSend[<any>EHeader.AUTHORIZATION_GOOGLE] = headers[EHeader.AUTHORIZATION_GOOGLE] || '__TOKEN_FROM_TEST_DATA__';
        if (typeof headers[EHeader.AUTHORIZATION_AZURE] !== 'undefined') headerObjToSend[<any>EHeader.AUTHORIZATION_AZURE] = headers[EHeader.AUTHORIZATION_AZURE] || '__TOKEN_FROM_TEST_DATA__';

        if (_.isEmpty(headerObjToSend)) return {}; // if no authorization header then no need to get token at all.

        headerObjToSend.isPrvTknReq = true;
        headerObjToSend.time = new Date();

        const tokenObj: any = <any>await this.getToken(hostAndPort, headerObjToSend);
        const returnObj = {};
        if (tokenObj[EHeader.AUTHORIZATION_AM]) returnObj[EHeader.AUTHORIZATION_AM] = tokenObj[EHeader.AUTHORIZATION_AM];
        if (tokenObj[EHeader.AUTHORIZATION_AM_USER]) returnObj[EHeader.AUTHORIZATION_AM_USER] = tokenObj[EHeader.AUTHORIZATION_AM_USER];
        if (tokenObj[EHeader.AUTHORIZATION_AWS]) returnObj[EHeader.AUTHORIZATION_AWS] = tokenObj[EHeader.AUTHORIZATION_AWS];
        if (tokenObj[EHeader.AUTHORIZATION_GOOGLE]) returnObj[EHeader.AUTHORIZATION_GOOGLE] = tokenObj[EHeader.AUTHORIZATION_GOOGLE];
        if (tokenObj[EHeader.AUTHORIZATION_AZURE]) returnObj[EHeader.AUTHORIZATION_AZURE] = tokenObj[EHeader.AUTHORIZATION_AZURE];
        return returnObj;
    }

    /** The private tokens of the headers asked for, by header name. Both go inside the encrypted channel of the panel. */
    async getToken(hostAndPort: string, headerObjToSend: any): Promise<Record<string, string>> {
        const body = { data: headerObjToSend };
        const resp = <any>(await this.http.post<IAPIResponse<Record<string, string>>>(hostAndPort + `${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.API_USERS}/token/is-server-ready-t`, body).toPromise()).data;
        return resp && typeof resp === 'object' ? resp : {};
    }

    getURlFromTab(tab: IAPIListTab, gUser: IUser, hostAndPort: string) {
        let url;
        const userBase = this.authCS.getUserPath(gUser);
        if (tab.testHook) {
            if (tab.apiCategory.id === EAPICategory.INSTANCES || tab.apiCategory.id === EAPICategory.SYSTEM_APIS) url = `${hostAndPort}${EApiPaths.API}${EApiPaths.CUSTOM_API}/${userBase}${EApiPaths.TEST_HOOK}`;
            else url = `${hostAndPort}${EApiPaths.API}${tab.api.url}`;
        } else {
            if (tab.apiCategory.id === EAPICategory.INSTANCES) {
                url = this.fillUrlParamsInURL(`${hostAndPort}${EApiPaths.API}/${tab.api.category.toString().toLowerCase()}/${userBase}${tab.api.url}`, tab);
            } else if (tab.apiCategory.id === EAPICategory.CUSTOM_APIS
                || tab.apiCategory.id === EAPICategory.SYSTEM_APIS) {
                url = `${hostAndPort}${EApiPaths.API}${tab.api.url}`;
            } else if (tab.apiCategory.id === EAPICategory.EVENTS) {
                url = `${hostAndPort}${EApiPaths.API}${EApiPaths.CUSTOM_API}/${userBase}${EApiPaths.TEST_HOOK}`;
            } else if (tab.apiCategory.id === EAPICategory.SCHEDULERS) {
                url = `${hostAndPort}${EApiPaths.API}${EApiPaths.CUSTOM_API}/${userBase}${EApiPaths.TEST_HOOK}`;
            } else if (tab.apiCategory.id === EAPICategory.MIGRATION_SCRIPT) {
                url = `${hostAndPort}${EApiPaths.API}${EApiPaths.CUSTOM_API}/${userBase}${EApiPaths.TEST_HOOK}`;
            } else if (tab.apiCategory.id === EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE) {
                url = `${hostAndPort}${EApiPaths.API}${EApiPaths.CUSTOM_API}/${userBase}${EApiPaths.TEST_HOOK}`;
            } else if (tab.apiCategory.id === EAPICategory.PROCESS_INITIALIZER) {
                url = `${hostAndPort}${EApiPaths.API}${EApiPaths.CUSTOM_API}/${userBase}${EApiPaths.TEST_HOOK}`;
            } else if (tab.apiCategory.id === EAPICategory.INSTANCE_HOOKS) {
                url = `${hostAndPort}${EApiPaths.API}${EApiPaths.CUSTOM_API}/${userBase}${EApiPaths.TEST_HOOK}`;
            } else if (tab.apiCategory.id === EAPICategory.DATABASE_HOOKS) {
                url = `${hostAndPort}${EApiPaths.API}${EApiPaths.CUSTOM_API}/${userBase}${EApiPaths.TEST_HOOK}`;
            } else if (tab.apiCategory.id === EAPICategory.COLLECTION_HOOKS) {
                url = `${hostAndPort}${EApiPaths.API}${EApiPaths.CUSTOM_API}/${userBase}${EApiPaths.TEST_HOOK}`;
            } else if (tab.apiCategory.id === EAPICategory.TOKEN_GENERATORS) {
                url = `${hostAndPort}${EApiPaths.API}${EApiPaths.CUSTOM_API}/${userBase}${EApiPaths.TEST_HOOK}`;
            }
        }
        return url;
    }

    getRequestMethod(tab: IAPIListTab) {
        if (tab.testHook && (tab.apiCategory.id === EAPICategory.INSTANCES || tab.apiCategory.id === EAPICategory.SYSTEM_APIS)) return ERequestMethod.POST.toLowerCase();
        else return tab.api.requestMethod.toLowerCase();
    }

    fillUrlParamsInURL(url: string, tab: IAPIListTab) {
        let tempUrl = url;
        for (const param of tab.api.params) {
            if (tempUrl.indexOf(param.name)) {
                const value = this.getPramValue(tab.api.params, <any>param.name);
                tempUrl = tempUrl.replace(`:${param.name}`, value);
            }
        }
        return tempUrl;
    }

    getPramValue(params: ISupportedAPIParam[], key: EParamKeys) {
        const param: ISupportedAPIParam = _.find(params, {
            name: key,
            isChecked: true,
        });
        return param?.value || '';
    }

    getRequestHeaders(tab: IAPIListTab, codeHash: ICodeHash): any {
        const headers = {};

        // need to send empty string so that we can replace aws/google/azure auth headers with test headers
        for (const header of tab.api.headers) {
            if (header.name && header.isChecked) {
                const value = header.value;
                if (typeof value !== 'undefined') headers[header.name] = header.value;
                else headers[header.name] = '';
            }
        }
        if (!_.isEmpty(codeHash)) headers[EHeader.CODE_HASH] = JSON.stringify(codeHash); // without toString number will not work in headers.
        if (tab.testHook) headers[EHeader.TEST_HOOK] = true;
        if (tab.apiCategory.id === EAPICategory.EVENTS) headers[EHeader.TEST_EVENT] = true;
        headers[EHeader.CONTENT_TYPE] = EContentType.JSON; // request content will always be in JSON.
        headers[EHeader.AUTHORIZATION] = this.authCS.getAccessToken(); // so in backend we can know that this request is coming from FE only.

        return headers;
    }

    cleanUpHeaders(headers: any, accessType: EAPIAccessType) {
        const headersNew = {};

        for (const key in headers) { // convert all keys in small
            // A row without a value is no header of the snippet
            const value = headers[key];
            if (value === undefined || value === null || (typeof value === 'string' && !value.trim())) continue;
            if (key && typeof key === 'string' && key.trim()) headersNew[key.toLowerCase()] = value;
        }
        delete headersNew[EHeader.CONTENT_TYPE];
        delete headersNew[EHeader.AUTHORIZATION]; // delete it everytime as it will not be provided by user.

        if (accessType === EAPIAccessType.TOKEN_ACCESS) {
            if (headersNew[EHeader.AUTHORIZATION_AM]) headersNew[EHeader.AUTHORIZATION_AM] = '__token__';
            if (headersNew[EHeader.AUTHORIZATION_AM_USER]) headersNew[EHeader.AUTHORIZATION_AM_USER] = '__token__';
            if (headersNew[EHeader.AUTHORIZATION_AWS]) headersNew[EHeader.AUTHORIZATION_AWS] = '__token__';
            if (headersNew[EHeader.AUTHORIZATION_GOOGLE]) headersNew[EHeader.AUTHORIZATION_GOOGLE] = '__token__';
            if (headersNew[EHeader.AUTHORIZATION_AZURE]) headersNew[EHeader.AUTHORIZATION_AZURE] = '__token__';
        }

        if (accessType === EAPIAccessType.IS_PUBLIC) {
            delete headersNew[EHeader.AUTHORIZATION_AM];
            delete headersNew[EHeader.AUTHORIZATION_AM_USER];
            delete headersNew[EHeader.AUTHORIZATION_AWS];
            delete headersNew[EHeader.AUTHORIZATION_GOOGLE];
            delete headersNew[EHeader.AUTHORIZATION_AZURE];
        }

        headersNew['Content-Type'] = EContentType.JSON; // backend library needs it in this format.
        return headersNew;
    }

    getFormData(tab: IAPIListTab): FormData {
        const formData = new FormData();
        for (const formItem of tab.api.reqBodyFormData) {
            if (formItem.value && formItem.name && formItem.isChecked) {
                if (formItem.type === ESupportedAPIParamType.files) {
                    const files: any[] = formItem.value || [];
                    for (let i = 0; i < files.length; i++) {
                        // formData.append('files', files[i]);
                        formData.append(formItem.name, files[i]);
                    }
                } else formData.append(formItem.name, formItem.value);
            }
        }
        return formData;
    }

    getFormDataAsJSONForPostman(tab: IAPIListTab) {
        const formData = [];
        for (const formItem of tab.api.reqBodyFormData) {
            if (formItem.value && formItem.name) {
                let type: string;
                if (formItem.type === ESupportedAPIParamType.file || formItem.type === ESupportedAPIParamType.files) type = 'file';
                else type = 'text';
                if (type === 'file') {
                    formData.push({
                        key: formItem.name,
                        src: ['YOUR FILE PATH'],
                        type,
                    });
                } else {
                    formData.push({
                        key: formItem.name,
                        value: formItem.value,
                        type,
                    });
                }
            }
        }
        return formData;
    }

    /**
     * We need empty value in Get ALL API so do not remove it. ex: key=contact_mobile>687326487632873   &   value=EMPTY_STRING
     */
    getQueryParams(tab: IAPIListTab): any {
        const queryParams = {};
        for (const queryParam of tab?.api?.queryParams || []) if (queryParam.name && queryParam.isChecked) queryParams[queryParam.name] = queryParam.value || '';
        return queryParams;
    }

    codeVersionChangedHookTesting(tab: IAPIListTab, codeVersion: IApiVersion) {
        if (!codeVersion || !tab.api) return;

        if (!tab.api.selectedVersionHook) {
            if (codeVersion.preHooks && codeVersion.preHooks.length) tab.api.selectedVersionHook = codeVersion.preHooks[0];
            else if (codeVersion.postHooks && codeVersion.postHooks.length) tab.api.selectedVersionHook = codeVersion.postHooks[0];
        } else {
            const existingHookIndex = [...(codeVersion.preHooks || []), ...(codeVersion.postHooks || [])].indexOf(tab.api.selectedVersionHook);
            if (existingHookIndex === -1) tab.api.selectedVersionHook = undefined;
        }

        this.hookValueChanged(tab);
    }

    hookValueChanged(tab: IAPIListTab) {
        if (tab.testHook && tab.editorCode) {
            if (tab.api.selectedVersionHook) tab.editorCode.setValue(tab.api.selectedVersionHook.hookCode);
            else tab.editorCode.setValue('');
        }
        this.applyCodeLanguage(tab);
    }

    private writtenOf(tab: IAPIListTab): { codeLanguage?: string, codeRuntime?: string } {
        return <any>(tab?.testHook ? tab.api?.selectedVersionHook : tab?.api) || {};
    }

    /** The code editor of a tab speaks the language of the code it shows : TypeScript unless the code names another one. */
    applyCodeLanguage(tab: IAPIListTab) {
        if (!tab?.editorCode) return;
        const language = (this.writtenOf(tab).codeLanguage || 'typescript').toLowerCase();
        this.monacoCS.setLanguage(tab.editorCode, EDITOR_LANGUAGES[language] || 'typescript');
    }

    // used in store and user side.
    async sendRequest(beType: EBackendType, tab: IAPIListTab, getHashApiFun, gUser: IUser, sandResComponent: { editorOptionsResponse, subscriptionResponse, loading: { response: boolean } }, API_BASE: string) {
        sandResComponent.loading.response = true;
        // The time of the answer before stays until the new one comes : the status line of the response keeps its place
        // while the request is on its way.
        const startObj = { start: undefined };
        tab.monacoDecorations = tab.monacoDecorations || [];
        this.monacoCS.clearEditorDecorations(tab.editorCode, tab.monacoDecorations);

        const codeHash: ICodeHash = <any>{};
        if (tab.apiCategory.id === EAPICategory.CUSTOM_APIS
            || tab.apiCategory.id === EAPICategory.EVENTS
            || tab.apiCategory.id === EAPICategory.SCHEDULERS
            || tab.apiCategory.id === EAPICategory.MIGRATION_SCRIPT
            || tab.apiCategory.id === EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE
            || tab.apiCategory.id === EAPICategory.PROCESS_INITIALIZER
            || tab.apiCategory.id === EAPICategory.INSTANCE_HOOKS
            || tab.apiCategory.id === EAPICategory.DATABASE_HOOKS
            || tab.apiCategory.id === EAPICategory.COLLECTION_HOOKS
            || tab.apiCategory.id === EAPICategory.TOKEN_GENERATORS
            || (tab.apiCategory.id === EAPICategory.INSTANCES && tab.testHook)
            || (tab.apiCategory.id === EAPICategory.SYSTEM_APIS && tab.testHook)) {
            // The code is tried in the language it is written in, on the runtime it names : the ones of its item, or of
            // the hook which is tried.
            const written: any = this.writtenOf(tab);
            // Right after an API is picked, its editor may not hold its code yet : the code it is about to show is sent,
            // never an empty editor (the backend would refuse it as data it can not read).
            const shown: string = tab.editorCode?.getValue() || '';
            const coming: string = tab.testHook
                ? tab.api.selectedVersionHook?.hookCode
                : (_.find(tab.api.codeVersions || [], { isActive: true })?.apiCodeStr ?? tab.api.code);
            const code = shown.trim() ? shown : (coming || shown);
            try {
                codeHash.hash = await getHashApiFun(code, tab.apiCategory.id, tab.api.runOnNativeProcess, written.codeLanguage, written.codeRuntime);
            } catch (error) {
                // The code could not be kept for the run : the answer of the backend says why, and the page stops waiting.
                sandResComponent.editorOptionsResponse.language = 'json';
                const answer = error?.error ?? {
                    success: false,
                    errors: [{ message: error?.message ?? String(error) }],
                };
                tab.editorResponse?.setValue(tab.response = this.generalCS.stringify(answer));
                tab.duration = '';
                tab.durationMS = undefined;
                sandResComponent.loading.response = false;
                return;
            }
            codeHash.apiId = tab.api.id;
            codeHash.apiCategory = tab.apiCategory.id;
        }

        const source = axios.CancelToken.source();
        const cancelToken = source.token;
        try {
            const resp = tab.axiosResponse = <any>await this.callApiAxios(startObj, tab, cancelToken, codeHash, gUser, API_BASE);
            resp.headers = resp.headers || {};
            let responseEditorValue: any = '';

            // set language for response monaco editor
            const contentType = resp.headers['content-type'] || EContentType.JSON;
            tab.responseContentType = contentType.toLowerCase();
            const fileName = resp.headers['content-filename'] || tab.api.name;
            if (tab.responseContentType.startsWith(EContentType.JSON)) {
                delete resp?.data?.logs;

                sandResComponent.editorOptionsResponse.language = 'json';
                // responseEditorValue = tab.response = resp.data;

                if (resp.data instanceof Blob) {
                    const blobData: Blob = resp.data;
                    responseEditorValue = JSON.parse(await blobData.text());
                } else responseEditorValue = tab.response = this.generalCS.stringify(resp.data);
            } else if (tab.responseContentType === EContentType.XML || tab.responseContentType === EContentType.APPLICATION_XML) {
                responseEditorValue = tab.response = resp.data;
                sandResComponent.editorOptionsResponse.language = 'xml';
                // // format content of monaco editor
                // setTimeout(() => {
                //     this.tabsListSelectedTab.editorResponse.getAction('editor.action.formatDocument').run();
                // }, 1000);
            } else if (tab.responseContentType.startsWith(EContentType.YAML)) {
                responseEditorValue = tab.response = resp.data;
                sandResComponent.editorOptionsResponse.language = 'yaml';
            } else if (tab.responseContentType.startsWith(EContentType.HTML)) {
                sandResComponent.editorOptionsResponse.language = 'html';
                if (typeof resp.data === 'string') responseEditorValue = tab.response = resp.data;
                else responseEditorValue = tab.response = JSON.stringify(resp.data);
            } else if (tab.responseContentType.startsWith(EContentType.TEXT)) {
                sandResComponent.editorOptionsResponse.language = 'plaintext';
                if (typeof resp.data === 'string') responseEditorValue = tab.response = resp.data;
                else responseEditorValue = tab.response = JSON.stringify(resp.data);
            } else if (this.generalCS.imageOrBinaryMime[tab.responseContentType]) {
                sandResComponent.editorOptionsResponse.language = 'plaintext';
                // The file goes to the downloads of the browser ; the editor says which one.
                const size = resp.data instanceof Blob ? `, ${resp.data.size} bytes` : '';
                responseEditorValue = tab.response = `File downloaded : ${fileName}${size}`;
                await this.generalCS.downloadFileFromBlob(contentType, resp.data, fileName);
            } else {
                sandResComponent.editorOptionsResponse.language = 'plaintext';
                if (typeof resp.data === 'string') responseEditorValue = tab.response = resp.data;
                else responseEditorValue = tab.response = JSON.stringify(resp.data);
            }
            sandResComponent.editorOptionsResponse = JSON.parse(JSON.stringify(sandResComponent.editorOptionsResponse)); // set new object to detect changes.

            try {
                tab.editorResponse.setValue(responseEditorValue);
            } catch (e) {
                this.ns.showError(`Unable to set response in UI. Seems too big. ${e?.message || ''}`);
                console.log(e);
            }

            setTimeout(() => {
                this.setLogsInEditor(resp, tab, API_BASE);
            });

            sandResComponent.loading.response = false;
            sandResComponent.subscriptionResponse = undefined;
            this.setDuration(startObj.start, tab); // calculate time taken by api
            this.monacoCS.highlightErrorInMonacoEditor(tab.editorCode, tab, 'MainSandbox.ts', tab.monacoDecorations);
            return resp;
        } catch (error) { // it should not come in this part because we have written try catch in callApiAxios
            console.log(error);
            sandResComponent.editorOptionsResponse.language = 'json';
            const errorResponse = error.response.data;
            tab.editorResponse.setValue(tab.response = this.generalCS.stringify(errorResponse));
            tab.axiosResponse = error.response;
            tab.duration = '';
            tab.durationMS = undefined;
            sandResComponent.loading.response = false;
            sandResComponent.subscriptionResponse = undefined;
        }
    }

    private async setLogsInEditor(resp, tab: IAPIListTab, API_BASE) {
        try {
            const requestId = resp.headers[EHeader.AM_REQUEST_ID];
            const logsResponse: IAPIResponse<any> = await this.feStoreCS.getApiLogs(API_BASE, requestId);
            tab.editorLogs.setValue(logsResponse.data || '');
            tab.log = logsResponse.data;
        } catch (e) {
            console.log(e);
        }
    }

    private setDuration(start, tab: IAPIListTab) {
        const end = moment();
        const duration = moment.duration(end.diff(start));
        const millis = duration.asMilliseconds();
        tab.durationMS = millis;
        if (millis > 1000) tab.duration = duration.asSeconds() + 's';
        else tab.duration = millis + 'ms';
    }

    public setCodeToAppropriateVersion(tab: IAPIListTab) {
        if (!tab.api.selectedVersion) return;
        if (tab.editorCode) {
            const editorCode = tab.editorCode.getValue() || '';
            if (tab.apiCategory.id === EAPICategory.CUSTOM_APIS
                || tab.apiCategory.id === EAPICategory.EVENTS
                || tab.apiCategory.id === EAPICategory.SCHEDULERS
                || tab.apiCategory.id === EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE
                || tab.apiCategory.id === EAPICategory.UTILITY_CLASS
            ) {
                tab.api.selectedVersion.apiCodeStr = editorCode;
                // console.log(`BACKUP : ${tab.api.selectedVersion.version} : ${editorCode}`);
            }
        }
    }

    unsubscribeFromRequest(sandResComponent: { editorOptionsResponse, subscriptionResponse, loading: { response: boolean } }) {
        if (sandResComponent.subscriptionResponse) sandResComponent.subscriptionResponse.unsubscribe();
        sandResComponent.loading.response = false;
    }
}
