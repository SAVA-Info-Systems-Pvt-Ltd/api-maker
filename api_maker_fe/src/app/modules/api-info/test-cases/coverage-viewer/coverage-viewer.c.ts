import { ChangeDetectionStrategy, ChangeDetectorRef, Component, Input, OnDestroy } from '@angular/core';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { FEStoreCS } from '../../../../../../common/app/services/fe-store-c.s';
import { GeneralCS } from '../../../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../../../common/app/services/notification-c.s';
import { MonacoEditorProxy } from '../../../../../../common/app/interfaces/shared/MonacoEditorProxy';
import { MonacoCS } from '../../../../../../common/app/services/monaco-c.s';
import { environment } from '../../../../../environments/environment';
import { ECoverageFileKind } from '../../../../enums/shared/ETestRun';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { ICoverageFile } from '../../../../interfaces/shared/test-run/ITestRun';
import { CodeLanguagesS, DEFAULT_CODE_LANGUAGE } from '../../../../services/utils/code-languages.s';
import { TEST_CASES_TOKENS } from '../test-cases.styles';

declare let $: any;

/**
 * One covered file, line by line : the code of the custom API (in its language), the utility class or the test case,
 * with the lines which ran and the ones which did not marked in the gutter and washed in colour (see the styles of the
 * Monaco page, `amCovHit` and `amCovMiss`). What the IDE shows from `coverage/lcov.info` after `npm run test`, here.
 */
@Component({
    selector: 'app-coverage-viewer',
    templateUrl: './coverage-viewer.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
    styles: [TEST_CASES_TOKENS, `
        .cw-title { display: flex; align-items: center; gap: 10px; min-width: 0; flex: 1; }
        .cw-name { font-weight: 700; color: var(--content-primary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
        .cw-path { font-size: 11px; color: var(--content-tertiary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
        .cw-pct { font-size: 13px; font-weight: 800; color: var(--st); white-space: nowrap; font-variant-numeric: tabular-nums; }
        .cw-pct small { font-weight: 500; color: var(--content-tertiary); margin-left: 5px; }
        .cw-legend { display: flex; flex-wrap: wrap; gap: 6px 14px; padding: 6px 2px 8px; font-size: 11.5px; color: var(--content-tertiary); }
        .cw-legend i { display: inline-block; width: 10px; height: 10px; border-radius: 2px; margin-right: 5px; vertical-align: -1px; }
        .cw-legend .missed { color: var(--tc-fail); }
        .cw-legend .missed b { font-weight: 600; }
        .cw-editor { height: calc(100vh - 215px); overflow: hidden; border-radius: 8px; border: 1px solid var(--tc-hairline); }
    `],
})
export class CoverageViewerC implements OnDestroy {
    @Input() modalId = 'idCoverageViewer';

    file: ICoverageFile | null = null;
    loading = false;
    editor: MonacoEditorProxy;
    editorOptions = {
        readOnly: true,
        language: 'typescript',
        contextmenu: false,
    };

    missedText = '';
    private decorations: string[] = [];
    private pendingSource: string | null = null;
    /** The language of the editor for the file shown. */
    private editorLanguage = DEFAULT_CODE_LANGUAGE;
    private hostAndPort = environment.BE_HOST_PORT;

    constructor(
        private feStoreCS: FEStoreCS,
        private authCS: AuthCS<IUser>,
        private generalCS: GeneralCS,
        private ns: NotificationCS,
        private cd: ChangeDetectorRef,
        private monacoS: MonacoCS,
        private codeLanguagesS: CodeLanguagesS,
    ) {
    }

    async show(file: ICoverageFile) {
        this.file = file;
        this.missedText = this.missedRanges(file);
        this.loading = true;
        this.cd.detectChanges();
        $(`#${this.modalId}`).modal('show');
        try {
            const [source, language] = await Promise.all([
                this.loadSource(file),
                this.codeLanguagesS.of(file.language || DEFAULT_CODE_LANGUAGE).catch(() => undefined),
            ]);
            this.editorLanguage = language?.editor || DEFAULT_CODE_LANGUAGE;
            this.pendingSource = source;
            this.render();
        } catch (e) {
            this.ns.showErrorFromResponse((<any>e)?.error || e, 'Unable to load the file.');
        }
        this.loading = false;
        this.cd.detectChanges();
    }

    hide() {
        $(`#${this.modalId}`).modal('hide');
    }

    editorGenerated(editor: MonacoEditorProxy) {
        this.editor = editor;
        this.render();
    }

    private render() {
        if (!this.editor || this.pendingSource === null || !this.file) return;
        this.monacoS.setLanguage(this.editor, this.editorLanguage);
        this.editor.setValue(this.pendingSource);
        const decorations: any[] = [];
        for (const line of Object.keys(this.file.lines || {})) {
            const lineNumber = Number(line);
            if (!(lineNumber > 0)) continue;
            const hit = this.file.lines[lineNumber] > 0;
            decorations.push({
                range: {
                    startLineNumber: lineNumber,
                    startColumn: 1,
                    endLineNumber: lineNumber,
                    endColumn: 1,
                },
                options: {
                    isWholeLine: true,
                    className: hit ? 'amCovHit' : 'amCovMiss',
                    linesDecorationsClassName: hit ? 'amCovGutterHit' : 'amCovGutterMiss',
                },
            });
        }
        this.decorations = this.editor.deltaDecorations(this.decorations, decorations) || [];
        const firstMissed = Object.keys(this.file.lines || {}).map(Number).filter(line => !(this.file.lines[line] > 0)).sort((a, b) => a - b)[0];
        if (firstMissed) this.editor.revealLineInCenter(firstMissed);
        this.pendingSource = null;
    }

    /** The code of the item as the account holds it now : of the version the path names (`versions/2/Faster.ts`), else the one it serves. */
    private async loadSource(file: ICoverageFile): Promise<string> {
        const user = <any>this.authCS.getUserId();
        if (file.kind === ECoverageFileKind.CUSTOM_API) {
            const res = await this.feStoreCS.queryFunction<any>(this.hostAndPort, {
                find: <any>{
                    user,
                    name: file.name,
                    active: true,
                },
                select: <any>{
                    functionCode: 1,
                    versions: 1,
                },
            }).toPromise();
            const api = res?.data?.[0];
            const version = /\/versions\/([^/]+)\//.exec(file.path || '')?.[1];
            const ofVersion = version === undefined ? undefined : (api?.versions || []).find(item => String(item?.version) === version);
            return ofVersion?.apiCodeStr ?? api?.functionCode ?? '';
        }
        if (file.kind === ECoverageFileKind.UTILITY_CLASS) {
            const slash = file.name.lastIndexOf('/');
            const folderPath = slash >= 0 ? file.name.slice(0, slash + 1) : '';
            const name = slash >= 0 ? file.name.slice(slash + 1) : file.name;
            const res = await this.feStoreCS.queryUtilityClasses<any>(this.hostAndPort, {
                find: <any>{
                    user,
                    folderPath,
                    name,
                    active: true,
                },
                select: <any>{ utilityClassCode: 1 },
            }).toPromise();
            return res?.data?.[0]?.utilityClassCode || '';
        }
        const res = await this.feStoreCS.queryTestCases<any>(this.hostAndPort, {
            find: <any>{
                user,
                name: file.name,
                active: true,
            },
            select: <any>{ testCaseCode: 1 },
        }).toPromise();
        return res?.data?.[0]?.testCaseCode || '';
    }

    /** "12-14, 20" : the lines which did not run, as ranges. */
    private missedRanges(file: ICoverageFile): string {
        const missed = Object.keys(file.lines || {}).map(Number).filter(line => !(file.lines[line] > 0)).sort((a, b) => a - b);
        if (!missed.length) return '';
        const ranges: string[] = [];
        let start = missed[0];
        let previous = missed[0];
        for (let index = 1; index <= missed.length; index++) {
            const line = missed[index];
            if (line === previous + 1) {
                previous = line;
                continue;
            }
            ranges.push(start === previous ? `${start}` : `${start}-${previous}`);
            start = line;
            previous = line;
        }
        return ranges.join(', ');
    }

    coverageClass(): string {
        const percent = this.file?.totals.percent ?? 100;
        if (percent >= 80) return 'st-passed';
        if (percent >= 50) return 'st-cancelled';
        return 'st-failed';
    }

    kindLabel(): string {
        if (this.file?.kind === ECoverageFileKind.CUSTOM_API) return 'custom API';
        if (this.file?.kind === ECoverageFileKind.UTILITY_CLASS) return 'utility class';
        return 'test case';
    }

    ngOnDestroy(): void {
        this.generalCS.unsubscribe([]);
    }
}
