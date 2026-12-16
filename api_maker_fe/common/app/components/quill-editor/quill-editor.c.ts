import { ChangeDetectionStrategy, Component, ElementRef, EventEmitter, Input, NgZone, OnDestroy, OnInit, Output, ViewChild } from '@angular/core';

declare let Quill: any;

@Component({
    selector: 'app-quill-editor',
    templateUrl: './quill-editor.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class QuillEditorC implements OnInit, OnDestroy {
    @Input() isPageHeight: boolean;
    /** The height of the text when the place it is in sets it (the panel of an IDE) : `calc(100% - 42px)`. */
    @Input() height: string = '';

    /**
     * The text to show, as `getValue` gives it : shown when it is not the text now (what was typed comes back here
     * unchanged, and the cursor stays).
     */
    @Input() set value(value: string) {
        this.wanted = value ?? '';
        if (this.quill && this.wanted !== this.getValue()) this.setValue(this.wanted);
    }

    /** What was typed : the text as `getValue` gives it. */
    @Output() textChange = new EventEmitter<string>();

    @ViewChild('idQuillEditor', { static: true }) idQuillEditor: ElementRef;
    quill: any;
    /** The text given before the editor was made. */
    private wanted: string | null = null;

    constructor(
        private ngZone: NgZone,
    ) {
    }

    async ngOnInit() {
        this.ngZone.runOutsideAngular(() => {
            const icons = Quill.import('ui/icons');
            icons.table = '<i class="fas fa-table fa-fw text-body"></i>';

            // video =
            this.quill = new Quill(this.idQuillEditor.nativeElement, {
                modules: {
                    toolbar: [
                        [{ font: [] }, { size: [] }],
                        [{ header: [5, 6] }],
                        ['bold', 'italic', 'underline', 'strike'],
                        [{ color: [] }, { background: [] }],
                        [{ script: 'super' }, { script: 'sub' }],
                        ['blockquote', 'code-block'],
                        [{ list: 'ordered' }, { list: 'bullet' }, { indent: '-1' }, { indent: '+1' }],
                        ['direction', { align: [] }],
                        ['link', 'video', 'formula'], // 'image',
                        ['clean', 'table'],
                        ['spanblock'],
                    ],
                    table: true, // Ex: https://openbase.com/js/quill-table-ui // Ex: https://codepen.io/moghya/pen/wmKLYR?editors=1010
                    tableUI: true, // Ex: https://codepen.io/volser/pen/QWWpOpr?editors=1010
                },
                placeholder: 'Compose an documentation...',
                theme: 'snow',
            });

            // table button click handler.
            const toolbar = this.quill.getModule('toolbar');
            toolbar.addHandler('table', () => {
                const table = this.quill.getModule('table');
                table.insertTable(3, 3);
            });

            if (this.wanted !== null) this.setValue(this.wanted);
            this.quill.on('text-change', (delta: any, before: any, source: string) => {
                if (source === 'user') this.ngZone.run(() => this.textChange.emit(this.getValue()));
            });
        });
    }

    /** An editor with no text and no embed gives '' : saved, it would read as documentation. */
    getValue() {
        const ops: any[] = this.quill.editor.delta.ops || [];
        if (ops.every((op) => typeof op.insert === 'string' && !op.insert.trim())) return '';
        return JSON.stringify(ops);
    }

    public setValue(value: string) {
        try {
            this.quill.setContents(JSON.parse(value || '{}'));
        } catch (e) {
            this.quill.setContents({});
        }
    }

    ngOnDestroy(): void {
    }
}
