/**
 * The editors which show a text of a tab of API Testing : its response (`editorResponse`, the text `response`) and its
 * logs (`editorLogs`, the text `log`). The page has one of each, the panel of an IDE opened from the page one more
 * while it is open. The tab writes into the editor which came last ; when that one goes, the one before it is the
 * tab's editor again, and is given the text it missed meanwhile. tests/api-testing/tab-editors.test.js runs it in node.
 */

/** What the tab needs of an editor (MonacoEditorProxy). */
export interface ITabEditor {
    setValue(value: string): void;
}

export type TTabEditorField = 'editorResponse' | 'editorLogs';

/** The editors of each field of each tab, the one which came last at the end. */
const holders = new WeakMap<object, Map<TTabEditorField, ITabEditor[]>>();

function listOf(tab: object, field: TTabEditorField): ITabEditor[] {
    let fields = holders.get(tab);
    if (!fields) {
        fields = new Map();
        holders.set(tab, fields);
    }
    let list = fields.get(field);
    if (!list) {
        list = [];
        fields.set(field, list);
    }
    return list;
}

/** An editor shows the field of the tab from now on ; `replacing` : the editor it takes over from (its component made it again). */
export function holdTabEditor(tab: any, field: TTabEditorField, editor: ITabEditor, replacing?: ITabEditor | null) {
    if (!tab || !editor) return;
    const list = listOf(tab, field);
    for (const gone of [editor, replacing]) {
        const at = gone ? list.indexOf(gone) : -1;
        if (at >= 0) list.splice(at, 1);
    }
    list.push(editor);
    tab[field] = editor;
}

/**
 * An editor goes : when it was the one of the tab, the one before it is again (`text` : what the tab holds now, which it
 * shows). The editor of the tab now, or null.
 */
export function releaseTabEditor(tab: any, field: TTabEditorField, editor: ITabEditor | null | undefined, text: string): ITabEditor | null {
    if (!tab || !editor) return null;
    const list = listOf(tab, field);
    const at = list.indexOf(editor);
    if (at >= 0) list.splice(at, 1);
    if (tab[field] !== editor) return tab[field] || null;
    const before = list[list.length - 1] || null;
    tab[field] = before || undefined;
    if (before) before.setValue(text || '');
    return before;
}
