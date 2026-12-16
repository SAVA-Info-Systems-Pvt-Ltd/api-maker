import { HttpClient } from '@angular/common/http';
import { ChangeDetectorRef, Component, OnInit } from '@angular/core';
import { GeneralCS } from '../../../../../../common/app/services/general-c.s';
import { MonacoCS } from '../../../../../../common/app/services/monaco-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { environment } from '../../../../../environments/environment';
import { InstanceS } from '../../../../services/models/instance.s';
import { editor } from '../../../../../types/monaco/monaco';
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';

@Component({
    selector: 'app-ts-gen-interfaces-layout',
    templateUrl: './ts-gen-interfaces-layout.c.html',
    styles: [`
    `],
})
export class TsGenInterfacesLayoutC implements OnInit {
    projectType: string = 'AM';
    BE_HOST_PORT: string = environment.BE_HOST_PORT;
    DOCS_HOST_PORT = environment.DOCS_HOST_PORT;
    loading = {
        grid: false,
    };

    editorGeneratedInterfaces: MonacoEditorProxy;
    editorOptions: IStandaloneEditorConstructionOptions = {
        readOnly: false,
        language: 'typescript',
        contextmenu: true,
    };

    gridKey = IModelBaseProps._id;
    rows: IRow[] = [];
    selectedRow: IRow = null;

    constructor(
        public cd: ChangeDetectorRef,
        private instanceS: InstanceS,
        private monacoS: MonacoCS,
        public http: HttpClient,
        private generalS: GeneralCS,
    ) {
    }

    ngOnInit(): void {
        this.generalS.setNewTitle('TypeScript Interfaces');
        this.rows.push({
            _id: 'db-interfaces.ts',
            name: 'db-interfaces.ts',
        }, {
            _id: 'types.ts',
            name: 'types.ts',
        });
        setTimeout(() => {
            this.selectedRow = this.rows[0];
            this.itemSelected().then();
        }, 100);
    }

    async itemSelected() {
        if (!this.editorGeneratedInterfaces) return;
        if (!this.selectedRow) {
            this.editorGeneratedInterfaces.setValue('');
            return;
        }
        this.loading.grid = true;
        let value;
        if (this.selectedRow._id === 'db-interfaces.ts') {
            const res = await this.instanceS.getGeneratedInterfaceCode<string>(this.selectedRow);
            value = res.data['file:///node_modules/@types/db-interfaces.d.ts'];
        } else if (this.selectedRow._id === 'types.ts') {
            value = await this.getP('/assets/schema-types/types.ts');
            value = this.cleanTagLines(value);
        }
        this.editorGeneratedInterfaces.setValue(value);
        // Another file starts at its first line, not where the one before was scrolled to.
        this.editorGeneratedInterfaces.setScrollTop(0);
        this.monacoS.formatDocument(this.editorGeneratedInterfaces);
        setTimeout(() => {
            this.loading.grid = false;
        }, 500);
    }

    cleanTagLines(generatedContent: string) {
        const lines = generatedContent.split('\n');
        const newLines = [];
        for (const line of lines) {
            if (line.endsWith(' : start') || line.endsWith(' : end')) {
                // do nothing
            } else newLines.push(line);
        }
        return newLines.join('\n');
    }

    async editorGenerated(editor) {
        this.editorGeneratedInterfaces = editor;
        await this.itemSelected();
    }

    getP(url: string): Promise<string> {
        return this.http.get<string>(url, { responseType: 'text' as 'json' }).toPromise();
    }

    async downloadTSGeneratedInterfaces() {
        this.generalS.downloadFile(this.editorGeneratedInterfaces.getValue(), this.selectedRow.name);
    }
}

interface IRow {
    _id: string;
    name: string;
}
