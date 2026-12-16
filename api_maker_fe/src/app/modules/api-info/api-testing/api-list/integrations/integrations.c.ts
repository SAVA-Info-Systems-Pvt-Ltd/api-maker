import { ChangeDetectionStrategy, ChangeDetectorRef, Component, Input, OnInit } from '@angular/core';
import { AuthCS } from '../../../../../../../common/app/services/auth-c.s';
import { FEStoreCS } from '../../../../../../../common/app/services/fe-store-c.s';
import { GeneralCS } from '../../../../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../../../../common/app/services/notification-c.s';
import { EApiRequestBodyType, ERequestMethod, IAPIResponse } from '../../../../../../assets/schema-types/types';
import { environment } from '../../../../../../environments/environment';
import { IUser } from '../../../../../interfaces/shared/models/IUser';
import { IAPIListTab } from '../../../../../interfaces/shared/pages/api-list/IAPIListTab';
import { EPostmanBodyMode, IPostmanCGLanguageListRes } from '../../../../../interfaces/shared/postman-cg/IPostmanCGLanguageListRes';
import { ApiCS } from '../../../../../../../common/app/services/api-c.s';

declare let Prism: any;

@Component({
    selector: 'app-integrations',
    templateUrl: './integrations.c.html',
    styles: [`
        /* Generated integration snippet — the surface must be the SAME brand slab as the
           Monaco editors used everywhere else in the app, i.e. the editor theme's own
           'editor.background' / 'editor.foreground' (see src/assets/public/monaco-editor/index.js:
           'vscode-dark-plus' #0E1726 / #D6E2F2, 'vscode-light-plus' #FBFCFE / #0C2033) — not a
           darkened or lightened variant of it.
           The <pre> intentionally has no language-* class: Prism's okaidia theme paints its
           olive #272822 background on pre[class*="language-"], and the highlighting works off
           the inner <code> alone. */
        .integration-code {
            background: var(--am-slate-10);
            border: 1px solid rgba(var(--am-blue-66-rgb), .18);
            border-radius: 6px;
            padding: 0.6rem 0.8rem;
            overflow: auto;
        }
        .integration-code code {
            background: transparent;
            color: var(--am-slate-92);
            text-shadow: none;
        }

        /* ===== Light theme ===== */
        :host-context(html.LIGHT) .integration-code {
            background: var(--am-slate-100);
            border-color: rgba(var(--am-blue-35-rgb), .14);
        }
        /* !important beats the global light-theme rule code[class*="language-"] { color: ... !important } */
        :host-context(html.LIGHT) .integration-code code { color: var(--am-slate-17) !important; }
    `],
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class IntegrationsC implements OnInit {
    @Input() tabData: IAPIListTab; // selected tab from tabsList
    @Input() hostAndPort: string;

    allLanguages: IPostmanCGLanguageListRes[] = [];
    EApiRequestBodyType = EApiRequestBodyType;

    constructor(public generalS: GeneralCS,
                private feStoreCS: FEStoreCS,
                private apiS: ApiCS,
                private authCS: AuthCS<IUser>,
                private notificationS: NotificationCS,
                public cd: ChangeDetectorRef,
    ) {
    }

    ngOnInit() {
        this.init().then();
        this.cd.detectChanges();
    }

    async init() {
        this.allLanguages = (<IAPIResponse<IPostmanCGLanguageListRes[]>>await this.feStoreCS.getLanguageList(this.hostAndPort).toPromise()).data;
        // the tab can lose its API while the language list is loading (changing instance/database/collection clears
        // it), and this component is then on its way out - the snippet has nothing left to be built from.
        if (!this.tabData?.api) return;
        this.tabData.integrationLang = this.allLanguages[0];
        this.integrationLangChange(this.tabData.integrationLang).then();
        this.cd.detectChanges();
    }

    async copyToClipboardCodeIntegration(tab: IAPIListTab) {
        const copyText: string = $(`#idPrismCss_${this.tabData.id}`).text();
        const ok = await this.generalS.copyToClipboard(copyText);
        if (ok) this.notificationS.showSuccess('Copied.');
        else this.notificationS.showError('Unable to copy to clipboard.');
    }

    async integrationLangChange(langItem: IPostmanCGLanguageListRes) {
        // every field below is read off the selected API, so a tab whose API was cleared has no snippet to show.
        if (!langItem || !this.tabData?.api) return;
        const jqObj = $(`#idPrismCss_${this.tabData.id}`);
        const tempLangItem: IPostmanCGLanguageListRes = JSON.parse(JSON.stringify(langItem));
        tempLangItem.url = this.apiS.getURlFromTab(<any>this.tabData, this.authCS.gUser, environment.BE_HOST_PORT);
        tempLangItem.header = <any>await this.apiS.getRequestHeaders(<any>this.tabData, undefined);
        if (this.tabData.api.requestMethod === ERequestMethod.POST || this.tabData.api.requestMethod === ERequestMethod.PUT) {
            if (this.tabData.api.requestBodyType === EApiRequestBodyType.JSON) {
                if (this?.tabData?.editorBody?.getValue() !== null) {
                    try {
                        tempLangItem.body = JSON.parse(this.tabData.editorBody.getValue());
                        if (tempLangItem.body === null || typeof tempLangItem.body === 'string') tempLangItem.body = {};
                    } catch (e) {
                        tempLangItem.body = {};
                    }
                } else tempLangItem.body = {};
                tempLangItem.bodyMode = EPostmanBodyMode.raw;
            } else if (this.tabData.api.requestBodyType === EApiRequestBodyType.FORM_DATA) {
                tempLangItem.body = this.apiS.getFormDataAsJSONForPostman(<any>this.tabData);
                tempLangItem.bodyMode = EPostmanBodyMode.formdata;
            }
        }
        tempLangItem.method = this.tabData.api.requestMethod;
        tempLangItem.queryParams = this.apiS.getQueryParams(<any>this.tabData);
        tempLangItem.header = <any>this.apiS.cleanUpHeaders(tempLangItem.header, this.tabData.api.apiAccessType);

        const resp: IAPIResponse<string> = <any>await this.feStoreCS.getSnippet(this.hostAndPort, tempLangItem).toPromise();
        let syntaxMode = langItem.syntax_mode;
        if (syntaxMode === 'golang') syntaxMode = 'go';
        if (syntaxMode === 'c_cpp') syntaxMode = 'cpp';

        jqObj.attr('class', `language-${syntaxMode}`);
        jqObj.text(resp.data);
        Prism.highlightElement(document.getElementById(`idPrismCss_${this.tabData.id}`));
    }
}
