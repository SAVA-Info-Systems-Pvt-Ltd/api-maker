import { Injectable } from '@angular/core';
import { Router } from '@angular/router';
import * as _ from 'lodash';
import { Subject } from 'rxjs';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EHeader, ESupportedAPIParamType, ISupportedAPIParam } from '../../assets/schema-types/types';
import { ELocalStorage } from '../enums/ELocalStorage';
import { EMessageReceivedFor } from '../enums/EMessageReceivedFor';
import { EQueryParam } from '../enums/EQueryParam';
import { EViewMode } from '../enums/EViewMode';
import { EAPICategory } from '../enums/shared/EAPICategory';
import { IApiUser } from '../interfaces/shared/models/IApiUser';
import { IName } from '../interfaces/shared/models/IUtilityInterfaces';
import { IDocsEventData } from '../interfaces/shared/monaco-types/IEditorTypesLoadRequest';
import { ISupportedAPI } from '../interfaces/shared/pages/api-list/ISupportedAPI';
import { IKTreeBaseItem } from '../interfaces/shared/plugins/k/IKTreeBaseItem';
import { NotificationCS } from './notification-c.s';
import { EComponentNames } from '../enums/shared/fe/EComponentNames';
import { IPrimeNGTreeBaseItem } from '../interfaces/shared/plugins/primeng/IPrimeNGTreeBaseItem';
import { editor } from '../../../src/types/monaco/monaco';
import { IOutputObj } from '../../../src/app/interfaces/shared/IOutputObj';
import { MonacoEditorProxy } from '../interfaces/shared/MonacoEditorProxy';

declare const CryptoJS: any;

@Injectable({ providedIn: 'root' })
export class GeneralCS {
    apiVersionRegex2 = /(\d)+\.(\d)+\.(\d)+/;
    apiVersionRegex3 = /^\d+(\.\d+)*$/;
    messageReceived = new Subject<IDocsEventData>();
    messageReceivedFor: EMessageReceivedFor;

    // Same in frontend
    imageOrBinaryMime = {
        'application/octet-stream': 1,
        'application/binary': 1,
        'application/x-binary': 1,
        'application/x-octet-stream': 1,
        'image/png': 1,
        'image/webp': 1,
        'image/bmp': 1,
        'image/tiff': 1,
        'image/svg+xml': 1,
        'image/heic': 1,
        'image/heif': 1,
        'image/x-icon': 1,
        'image/gif': 1,
        'image/jpeg': 1,
        'image/jpg': 1,
        'image/pjpeg': 1,
        'image/x-ms-bmp': 1,
    };

    constructor(
        private router: Router,
        private notificationCS: NotificationCS,
    ) {
        this.addMessageListener();
    }

    unsubscribe(subscriptions: ISubscription[]) {
        for (const sub of subscriptions) sub.unsubscribe();
    }

    stringify(obj: any, options?: any) {
        // return stringify(obj, Object.assign({indent: 4, maxLength: 120}, options));
        return JSON.stringify(obj, null, 4);
    }

    bytesToSize(bytes) {
        if (!bytes) return 'N/A';
        const sizes = ['Bytes', 'KB', 'MB', 'GB', 'TB'];
        if (bytes === 0) return 'N/A';
        const i = parseInt(<any>Math.floor(Math.log(Math.abs(bytes)) / Math.log(1024)), 10);
        if (i === 0) return `${bytes} ${sizes[i]})`;
        return `${(bytes / (1024 ** i)).toFixed(1)} ${sizes[i]}`;
    }

    onlyTwoPrecision(value: number, precision = 2) {
        return parseFloat((value).toFixed(precision).toString());
    }

    getEncryptedString(obj: any, p: string) {
        try {
            if (typeof obj === 'string' || typeof obj === 'number' || typeof obj === 'number') return CryptoJS.AES.encrypt(obj, p).toString();
            else return CryptoJS.AES.encrypt(JSON.stringify(obj), p).toString();
        } catch (e) {
            console.log(e);
        }
    }

    public getDecryptedObject(encryptedStr: string, p: string) {
        let obj;
        try {
            const decrypted = CryptoJS.AES.decrypt(encryptedStr, p);
            const decryptedStr = decrypted.toString(CryptoJS.enc.Utf8);
            if (decryptedStr) obj = JSON.parse(decryptedStr);
        } catch (e) {
            console.log(e);
        }
        return obj;
    }

    /**
     * The passphrase of what the panel keeps encrypted in the local storage of the browser (the user and its tokens,
     * the remembered x-custom-authorization) : made at random once per browser, and gone with the logout, which
     * empties the storage. It keeps those values from being read as they are; the panel itself carries no secret
     * (its requests go inside the encrypted channel of `SecureChannelCS`).
     */
    localSecret(): string {
        let secret = localStorage.getItem(ELocalStorage.LOCAL_SECRET);
        if (!secret) {
            const bytes = crypto.getRandomValues(new Uint8Array(32));
            secret = Array.from(bytes, byte => byte.toString(16).padStart(2, '0')).join('');
            localStorage.setItem(ELocalStorage.LOCAL_SECRET, secret);
        }
        return secret;
    }

    public getDecryptedString(encryptedStr: string, p: string) {
        const decrypted = CryptoJS.AES.decrypt(encryptedStr, p);
        try {
            return decrypted.toString(CryptoJS.enc.Utf8);
        } catch (e) {
            console.log(e);
        }
    }

    async resetUrlParams(params: EQueryParam[]) {
        for (const param of params) await this.setQueryParam(param, null);
    }

    async setQueryParam(key: string, value: string) {
        await this.router.navigate([], {
            queryParams: { [key]: value },
            queryParamsHandling: 'merge',
        });
    }

    public async downloadFileFromBlob(contentType, base64Data: any, fileName) {
        // console.log('base64Data length ', base64Data.length);
        const a = document.createElement('a');
        document.body.appendChild(a);
        a.style.display = 'none';

        // https://ionicframework.com/blog/converting-a-base64-string-to-a-blob-in-javascript/
        // https://base64.guru/converter/decode/file
        let blob;
        try {
            if (base64Data instanceof Blob) {
                blob = base64Data;
            } else {
                const base64Response = await fetch(`data:${contentType};base64,` + base64Data);
                blob = await base64Response.blob();
            }

            const url = window.URL.createObjectURL(blob);
            a.href = url;
            a.download = fileName;
            a.click();
            window.URL.revokeObjectURL(url);
        } catch (e) {
            console.log(e);
            if (e?.message === 'Failed to fetch') {
                this.notificationCS.showWarning(`Please select 'x-am-content-type-response' to 'application/octet-stream' to download file. Please return data in this format from custom API 'data:image/png;base64,____base64_content____'. Failed to fetch.`);
            } else {
                this.notificationCS.showErrorMessageFromErrorObject(e);
            }
        }
    }

    public getUtf8FromBase64String(base64Content: string) {
        const binaryString = atob(base64Content);
        const bytes = new Uint8Array([...binaryString].map(char => char.charCodeAt(0))); // Convert binary string to Uint8Array
        return new TextDecoder('utf-8').decode(bytes); // Decode bytes to UTF-8 string
    }

    characters = 'abcdefghijklmnopqrstuvwxyz0123456789';

    public getRandomString(size: number) {
        let result = '';
        const charactersLength = this.characters.length;
        for (let i = 0; i < size; i++) result += this.characters.charAt(Math.floor(Math.random() * charactersLength));
        return result;
    }

    numbers = '0123456789';

    public getRandomNumber(size: number) {
        let result = '';
        const charactersLength = this.numbers.length;
        for (let i = 0; i < size; i++) result += this.numbers.charAt(Math.floor(Math.random() * charactersLength));
        return result;
    }

    charactersCapitals = 'abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ';

    public getRandomStringWithCapitals(size: number) {
        let result = '';
        const charactersLength = this.charactersCapitals.length;
        for (let i = 0; i < size; i++) result += this.charactersCapitals.charAt(Math.floor(Math.random() * charactersLength));
        return result;
    }

    public generateMongoObjectId() {
        const timestamp = (new Date().getTime() / 1000 | 0).toString(16);
        return timestamp + 'xxxxxxxxxxxxxxxx'.replace(/[x]/g, () => {
            return (Math.random() * 16 | 0).toString(16);
        }).toLowerCase();
    }

    setDefaultValueOfUserAuthorizationHeader(api: ISupportedAPI, user_authorizations: IName[]) {
        if (!api) return;
        const headers = api.headers;
        for (const header of headers || []) {
            if (header.name === EHeader.AUTHORIZATION_AM_USER && header.type === ESupportedAPIParamType.user_authorization) {
                if (user_authorizations.length) {
                    header.valueTemp = user_authorizations[0];
                    header.value = user_authorizations[0].name;
                } else {
                    header.valueTemp = undefined;
                    header.value = undefined;
                }
            }
        }
    }

    setDefaultValueOfAMAuthorizationHeader(api: ISupportedAPI, am_authorizations: IApiUser[]) {
        const headers = api.headers;
        for (const header of headers || []) {
            if (header.name === EHeader.AUTHORIZATION_AM && header.type === ESupportedAPIParamType.am_authorization) {
                if (am_authorizations.length) {
                    header.valueTemp = am_authorizations[0];
                    header.value = am_authorizations[0]._id;
                    api.apiUser = am_authorizations[0];
                } else {
                    header.valueTemp = undefined;
                    header.value = undefined;
                }
            }
        }
    }

    /**
     * x-custom-authorization is typed by hand and is the same token across every API the user tests, so it is
     * remembered between sessions instead of being retyped. It is a live credential, hence it is kept encrypted
     * and never written down in plain text.
     */
    saveCustomAuthorizationHeaderValue(value: string) {
        try {
            if (!value) {
                localStorage.removeItem(ELocalStorage.API_TESTING_CUSTOM_AUTHORIZATION);
                return;
            }
            const encrypted = this.getEncryptedString(value, this.localSecret());
            if (encrypted) localStorage.setItem(ELocalStorage.API_TESTING_CUSTOM_AUTHORIZATION, encrypted);
        } catch (e) {
            console.log(e);
        }
    }

    getSavedCustomAuthorizationHeaderValue(): string {
        try {
            const encrypted = localStorage.getItem(ELocalStorage.API_TESTING_CUSTOM_AUTHORIZATION);
            if (!encrypted) return '';
            return this.getDecryptedString(encrypted, this.localSecret()) || '';
        } catch (e) {
            // a value stored under an older passphrase, or a tampered one, decrypts to garbage or throws: drop it.
            console.log(e);
            return '';
        }
    }

    /**
     * Fills the remembered token in wherever the header came in empty - which is every time a different API is
     * picked or a fresh set of headers is loaded, because the API list always hands the header over with '' in it.
     * A value already on the header is left alone, so it never overwrites what the user just typed.
     */
    setDefaultValueOfCustomAuthorizationHeader(params: ISupportedAPIParam[]) {
        if (!params || !params.length) return;
        // checked before decrypting: this runs for every param list bound on the page, most of which never have it.
        const emptyCustomAuthParams = params.filter((o) => o.name === EHeader.AUTHORIZATION_CUSTOM && !o.value);
        if (!emptyCustomAuthParams.length) return;

        const savedValue = this.getSavedCustomAuthorizationHeaderValue();
        if (!savedValue) return;
        for (const param of emptyCustomAuthParams) param.value = savedValue;
    }

    public generateVersion(type: 'major' | 'minor' | 'patch', lastRow?: any, form?: any, versionName?: string) {
        if (lastRow) {
            const isValid = this.apiVersionRegex2.test(lastRow.version || lastRow.apiVersion);
            if (isValid) {
                const versionArr: string[] = (lastRow.version || lastRow.apiVersion).split('.');
                if (type === 'major') {
                    versionArr[0] = (parseInt(versionArr[0]) + 1).toString();
                    versionArr[1] = '0';
                    versionArr[2] = '0';
                } else if (type === 'minor') {
                    versionArr[1] = (parseInt(versionArr[1]) + 1).toString();
                    versionArr[2] = '0';
                } else if (type === 'patch') versionArr[2] = (parseInt(versionArr[2]) + 1).toString();

                const newVersion = versionArr.join('.');
                form.get(versionName).setValue(newVersion);
            } else form.get(versionName).setValue('1.0.0');
        } else form.get(versionName).setValue('1.0.0');
    }

    componentName: EComponentNames;

    addMessageListener() {
        window.addEventListener('message', event => {
            // const origin = event.origin;
            let eventData: IDocsEventData;
            if (typeof event.data === 'string') {
                // Only our own messages are JSON. Other frameworks post plain strings here too
                // (e.g. webpack HMR sends "webpackHotUpdate…" in dev), so a failed parse just means
                // "not for us" — swallow it instead of throwing.
                try {
                    eventData = JSON.parse(event.data);
                } catch (e) {
                    return;
                }
            } else if (typeof event.data === 'object' && event.data) eventData = event.data;

            if (!eventData) return;
            eventData.componentName = <any>this.componentName;
            this.messageReceived.next(eventData);
        });
    }

    /**
     * Wait for editor to be available upto 10 seconds, to assign value.
     */
    setValueInEditor<T>(mainObj: T, editorPropName: keyof T, value: string) {
        function setValueInEditor() {
            if (mainObj?.[editorPropName]) {
                const editor: MonacoEditorProxy = <any>mainObj[editorPropName];
                editor.setValue(value || '');
                return value || '';
            }
        }

        const setValue = setValueInEditor();
        if (typeof setValue !== 'undefined') return;

        let counter = 1;
        const interval = setInterval(() => {
            const setValueInEditorStr = setValueInEditor();
            if (typeof setValueInEditorStr !== 'undefined' || counter >= 10) clearInterval(interval);
            counter++;
        }, 100);
    }

    setIsExpandedStateFromOldMap(oldMap: { [_id: string]: IPrimeNGTreeBaseItem }, newMap: { [_id: string]: IPrimeNGTreeBaseItem }) {
        for (const key of Object.keys(newMap)) {
            const oldValue = oldMap[key];
            if (oldValue) {
                const newValue = newMap[key];
                newValue.expanded = oldValue.expanded;
            }
        }
    }

    isValidIPAddress(ipAddress) {
        if (/^(25[0-5]|2[0-4][0-9]|[01]?[0-9][0-9]?)\.(25[0-5]|2[0-4][0-9]|[01]?[0-9][0-9]?)\.(25[0-5]|2[0-4][0-9]|[01]?[0-9][0-9]?)\.(25[0-5]|2[0-4][0-9]|[01]?[0-9][0-9]?)$/.test(ipAddress)) {
            return true;
        }
        return false;
    }

    /** The address of a server as this browser reaches it : `__ip_address__` in BE_HOST_PORT stands for the host the
     *  browser opened the panel with, as the server writes it into the files of the panel. */
    withBrowserHost(address: string) {
        return (address || '').replace('__ip_address__', window.location.hostname);
    }

    isValidMongodbID(id: string) {
        return !!id.match(/^[0-9a-fA-F]{24}$/);
    }

    getValidMongoDBIdArr(idArr: string[]) {
        const onlyMongoDBIdArr: string[] = [];
        for (const idItem of idArr) {
            if (this.isValidMongodbID(idItem)) onlyMongoDBIdArr.push(idItem);
        }
        return onlyMongoDBIdArr;
    }

    getPrefixFromCategoryName(categoryName: EAPICategory) {
        if (categoryName === EAPICategory.CUSTOM_APIS) return 'CA';
        else if (categoryName === EAPICategory.INSTANCES) return 'IN';
        else if (categoryName === EAPICategory.SYSTEM_APIS) return 'SA';
        else if (categoryName === EAPICategory.EVENTS) return 'EV';
        else if (categoryName === EAPICategory.SCHEDULERS) return 'SC';
        else if (categoryName === EAPICategory.MIGRATION_SCRIPT) return 'MS';
        else if (categoryName === EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE) return 'WSN';
        else if (categoryName === EAPICategory.PROCESS_INITIALIZER) return 'PI';
        else if (categoryName === EAPICategory.WEB_SOCKET_EVENT) return 'WS';
        else if (categoryName === EAPICategory.AM_TEST_CASE) return 'TC';
        else if (categoryName === EAPICategory.UTILITY_CLASS) return 'UC';
        else return '';
    }

    /**
     * App-wide browser-tab title standard: every title is the page, or the selected API/item, alone : the favicon of
     * the brand (assets/brand) names the product. `categoryName` is kept for backward compatibility with existing call
     * sites but does not change the format.
     */
    static readonly TITLE_PREFIX = '';

    setNewTitle(newTitle: string, categoryName?: EAPICategory) {
        if (newTitle && newTitle.trim()) {
            // Strip any legacy app prefix a caller may still pass in ("API Maker - X",
            // "AM - X", or a bare "API Maker") so we apply exactly one. Note: we do NOT
            // strip a "XX:" token — a selected API/item name may legitimately contain one.
            const cleaned = newTitle
                .trim()
                .replace(/^AM\s*-\s*/i, '')
                .replace(/^API\s*Maker\s*-\s*/i, '')
                .replace(/^API\s*Maker\b\s*/i, '')
                .trim();
            const finalTitle = cleaned || newTitle.trim();
            document.title = `${GeneralCS.TITLE_PREFIX}${finalTitle}`;
            localStorage.setItem(ELocalStorage.NEW_TITLE, document.title);
        }
    }

    /**
     * Remembered tree/table preference for a screen. Anything other than the two
     * known values (missing key, corrupt value, storage blocked in private mode)
     * falls back to the caller's default rather than breaking the screen.
     *
     * Static so route modules can resolve a functional `redirectTo` for screens
     * whose two views are separate routes, without an injector.
     */
    static getViewMode(key: ELocalStorage, defaultMode: EViewMode): EViewMode {
        try {
            const saved = localStorage.getItem(key);
            return saved === EViewMode.TREE || saved === EViewMode.TABLE ? saved : defaultMode;
        } catch (e) {
            return defaultMode;
        }
    }

    static setViewMode(key: ELocalStorage, mode: EViewMode) {
        try {
            localStorage.setItem(key, mode);
        } catch (e) {
            // storage unavailable (private mode / quota) — preference just won't persist
        }
    }

    getViewMode(key: ELocalStorage, defaultMode: EViewMode): EViewMode {
        return GeneralCS.getViewMode(key, defaultMode);
    }

    setViewMode(key: ELocalStorage, mode: EViewMode) {
        GeneralCS.setViewMode(key, mode);
    }

    getEnumKey(enumClass, enumValue) {
        return Object.keys(enumClass)[Object.values(enumClass).indexOf(enumValue)];
    }

    convertFlatToTree(splitter: string, data: IOutputObj[], treeProperty: string): any[] {
        const treeNodes: IOutputObj[] = [];
        const treeNodesMap: Map<string, IOutputObj> = new Map();

        for (const obj of data) {
            const subKeys: string[] = _.filter(obj[treeProperty || 'name'].split(splitter), o => !!o);

            const joinedKeysBak: string[] = [];
            const joinedKeysCurrent: string[] = [];

            for (const subKey of subKeys) {
                joinedKeysCurrent.push(subKey); // AM, internal, key1
                const joinedKeysCurrentPath = joinedKeysCurrent.join(splitter); // AM:internal:key1
                const joinedKeysBakPath = joinedKeysBak.join(splitter);

                if (treeNodesMap.get(joinedKeysCurrentPath)) {
                    // current key is already there, So no need to create again.
                } else {
                    if (treeNodesMap.get(joinedKeysBakPath)) {
                        const outObj: IOutputObj = treeNodesMap.get(joinedKeysBakPath);
                        const newOutObj: IOutputObj = {
                            text: subKey,
                            _id: joinedKeysCurrentPath,
                            value: obj.value,
                        };
                        outObj.items = outObj.items || [];
                        outObj.items.push(newOutObj);
                        treeNodesMap.set(joinedKeysCurrentPath, newOutObj);
                    } else {
                        const outObj: IOutputObj = {
                            text: subKey,
                            _id: joinedKeysCurrentPath,
                            value: obj.value,
                        };
                        treeNodes.push(outObj);
                        treeNodesMap.set(joinedKeysCurrentPath, outObj);
                    }
                }
                joinedKeysBak.push(subKey);
            }
        }

        return treeNodes;
    }

    convertKTreeItemToPrimeNGTreeItem(treeItem: IKTreeBaseItem) {
        if (treeItem.items) {
            for (const tempItem of treeItem.items) this.convertKTreeItemToPrimeNGTreeItem(tempItem);
        }

        const primeNgItem: IPrimeNGTreeBaseItem = <any>treeItem;
        primeNgItem.key = treeItem._id;
        primeNgItem.data = treeItem.value;
        primeNgItem.children = treeItem.items || (<any>treeItem).children;
        primeNgItem.label = treeItem.text;
        primeNgItem.guid = treeItem.guid;
        delete treeItem.value;
        delete treeItem.items;
        delete treeItem.text;

        return primeNgItem;
    }

    getObjectsFromIdArray(idArray: string[], map: any) {
        const objects = [];
        for (const item of idArray) {
            if (map[item]) objects.push(map[item]);
        }
        return objects;
    }

    stopPropagation(event: Event) {
        if (!event) return;
        event.stopPropagation();
        event.stopImmediatePropagation();
        event.preventDefault();
    }

    /**
     * PrimeNG needs time to set parent field, so do it after some timeout.
     */
    setDataInSelectedRowsFromIdArr(
        newSelectionArray: string[],
        selectedRows: any[],
        allTreeItemsMap: any,
    ) {
        selectedRows.length = 0;
        for (const id of newSelectionArray) {
            const treeItem = allTreeItemsMap[id];
            if (treeItem) {
                selectedRows.push(treeItem);

                // Add parents also in the selected array.
                let tempTreeItem = treeItem;
                while (tempTreeItem.parent) {
                    selectedRows.push(tempTreeItem.parent);
                    tempTreeItem = tempTreeItem.parent;
                }
            }
        }
        const uniqueRows = _.uniq(selectedRows);
        selectedRows.length = 0;
        for (const item of uniqueRows) selectedRows.push(item);

        // set partial selected
        for (const item of selectedRows) {
            if (item.children) {
                // Every child should be in the list of selected otherwise it is partially selected.
                for (const child of item.children) {
                    if (selectedRows.indexOf(<any>child) === -1) {
                        item.partialSelected = true;

                        // Every parent is also partially selected.
                        let tempItem: IPrimeNGTreeBaseItem = item.parent;
                        while (tempItem) {
                            tempItem.partialSelected = true;
                            tempItem = tempItem.parent;
                        }

                        break;
                    }
                }
            }
        }
    }

    downloadFile(text: any, filename: string) {
        const element = document.createElement('a');
        element.setAttribute('href', 'data:text/plain;charset=utf-8,' + encodeURIComponent(text));
        element.setAttribute('download', filename);
        element.style.display = 'none';
        document.body.appendChild(element);
        element.click();
        document.body.removeChild(element);
    }

    public getMapOfAllItems(map: any, arr: IPrimeNGTreeBaseItem[]) {
        for (const item of arr) {
            map[item._id] = item;
            if (item?.children?.length) {
                this.getMapOfAllItems(map, item.children);
            }
        }
    }

    /**
     * Recursively set the `expanded` flag on every parent node of a PrimeNG tree.
     * Used to implement "Expand All" / "Collapse All" toolbar actions consistently across all tree views.
     * A new array reference is returned so change detection re-renders the tree.
     */
    public setTreeExpansion(nodes: any[], expanded: boolean): any[] {
        if (!nodes?.length) return nodes;
        for (const node of nodes) {
            if (node?.children?.length) {
                node.expanded = expanded;
                this.setTreeExpansion(node.children, expanded);
            }
        }
        return [...nodes];
    }

    public async sleep(ms: number) {
        await new Promise((resolve) => setTimeout(resolve, ms));
    }

    /**
     * Copy text to clipboard with fallback for incognito / non-secure-context / iframe-without-permission situations.
     * Tries navigator.clipboard first, then falls back to a hidden textarea + document.execCommand('copy').
     */
    public async copyToClipboard(text: string): Promise<boolean> {
        if (text === undefined || text === null) return false;
        const value = String(text);

        try {
            if (navigator && navigator.clipboard && navigator.clipboard.writeText && window.isSecureContext) {
                await navigator.clipboard.writeText(value);
                return true;
            }
        } catch (e) {
            // fall through to textarea fallback
        }

        try {
            const ta = document.createElement('textarea');
            ta.value = value;
            ta.setAttribute('readonly', '');
            ta.style.position = 'fixed';
            ta.style.top = '0';
            ta.style.left = '-9999px';
            ta.style.opacity = '0';
            document.body.appendChild(ta);
            const prevSelection = document.getSelection()?.rangeCount ? document.getSelection().getRangeAt(0) : null;
            ta.select();
            ta.setSelectionRange(0, ta.value.length);
            const ok = document.execCommand('copy');
            document.body.removeChild(ta);
            if (prevSelection) {
                const sel = document.getSelection();
                sel.removeAllRanges();
                sel.addRange(prevSelection);
            }
            return ok;
        } catch (e) {
            return false;
        }
    }

    public getLineNumberFromIndex(text: string, index: number) {
        if (index < 0 || index > text.length) {
            throw new Error('Index out of bounds');
        }

        const lines = text.split('\n');
        let charCount = 0;

        for (let i = 0; i < lines.length; i++) {
            const lineLength = lines[i].length + 1; // +1 for the newline character
            if (charCount + lineLength > index) {
                const lineNumberTemp = i + 1; // Line numbers are typically 1-based
                const columnNumber = index - charCount + 1; // Column numbers are typically 1-based
                return {
                    lineNumber: lineNumberTemp,
                    column: columnNumber,
                };
            }
            charCount += lineLength;
        }

        // If the index is at the very end of the text, return the last line and column
        const lastLine = lines.length;
        const lastColumn = lines[lines.length - 1].length + 1; // +1 for the end of the line
        return {
            lineNumber: lastLine,
            column: lastColumn,
        };
    }

    getDurationFromMS(millis: number): string {
        const millisSmall = Number((millis || 0).toFixed(2));
        let duration: string;
        if (millisSmall > 1000) duration = (millisSmall / 1000).toFixed(3) + ' ' + 's';
        else duration = millisSmall + ' ' + 'ms';

        return duration;
    }

    keepOnlyAlphanumeric(str: string) {
        str = str || '';
        // Use a regular expression to match and replace non-alphanumeric characters.
        // The expression is /[^\p{L}\p{N}]/gu.
        // [^...] matches any character not in the set.
        // \p{L} matches any Unicode letter.
        // \p{N} matches any Unicode number/digit.
        // The 'g' flag ensures all occurrences are replaced (global search).
        // The 'u' flag enables full Unicode support.
        return str.replace(/[^\p{L}\p{N}]/gu, '');
    }
}
