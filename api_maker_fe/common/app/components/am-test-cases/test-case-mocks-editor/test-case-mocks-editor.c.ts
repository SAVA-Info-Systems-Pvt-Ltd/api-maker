import { ChangeDetectionStrategy, ChangeDetectorRef, Component, ElementRef } from '@angular/core';
import { ETestCaseMockConditionType } from '../../../enums/shared/ETestCaseMockConditionType';
import { ITestCaseMock } from '../../../interfaces/shared/models/IAmTestCase';
import { GeneralCS } from '../../../services/general-c.s';
import { NotificationCS } from '../../../services/notification-c.s';
import { TEST_CASE_MOCKS_STYLES } from './test-case-mocks-editor.styles';
import {
    answerToText,
    codeMockText,
    conditionCovers,
    conditionToText,
    IMockMethod,
    IMockTemplate,
    IMockValue,
    MOCK_METHOD_GROUPS,
    MOCK_TEMPLATES,
    mockMethodOf,
    ordinal,
    parseMockText,
    POPULAR_MOCK_METHODS,
    shortMockValue,
    timesOf,
    toAnswer,
    toCondition,
    toErrorAnswer,
    toJs,
} from './test-case-mock-text';

/** A mock while it is edited : the texts as typed, read again on every change. */
interface IMockDraft {
    key: number;
    method: string | null;
    args: IMockArgDraft[];
    answer: string;
    /** The call fails with the error typed in `answer`. */
    fails: boolean;
    /** How many calls it answers, as typed : nothing for every call. */
    times: string;
}

interface IMockArgDraft {
    key: number;
    text: string;
}

interface IMockArgView {
    draft: IMockArgDraft;
    /** Name of the argument in the call : query, data, name... */
    name: string;
    ordinal: string;
    value: IMockValue;
    typeLabel: string;
    placeholder: string;
    hint: string;
    /** Why the mock can not be saved. */
    problem?: string;
    /** Why it would not do what it seems to. */
    warning?: string;
}

interface IMockView {
    draft: IMockDraft;
    index: number;
    method: IMockMethod | undefined;
    icon: string;
    args: IMockArgView[];
    /** Words of the button adding a condition on the next argument, empty when the call has no argument left. */
    nextArg: string;
    answer: IMockValue;
    /** The call fails with the error of the answer. */
    fails: boolean;
    /** How many calls it answers : nothing for every call. */
    times?: number;
    timesProblem?: string;
    answerType: string;
    answerHint: string;
    answerProblem?: string;
    answerWarning?: string;
    answerPlaceholder: string;
    canFormat: boolean;
    whenLine: string;
    returnLine: string;
    /** The answer or the error on the card, whose label already says which ; its count of calls goes beside it. */
    answerLine: string;
    /** The same mock written in the code of a test. */
    code: string;
    /** Index of the earlier mock which answers every call this one would : it never answers. */
    hiddenBy: number | null;
    error?: string;
    warning?: string;
}

/**
 * The mocks of a test case, edited in place : the list on the left in the order the sandbox tries them, the selected
 * one on the right as a sentence (when the test calls this, with these arguments, answer that). Values are typed the
 * way a test writes them and their type is read from the text, so there is no type to pick. The mocks are saved with
 * the test case : the dialog reads them with collect().
 */
@Component({
    selector: 'app-test-case-mocks-editor',
    templateUrl: './test-case-mocks-editor.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
    styles: [TEST_CASE_MOCKS_STYLES],
})
export class TestCaseMocksEditorC {
    drafts: IMockDraft[] = [];
    views: IMockView[] = [];
    selected: IMockDraft | null = null;
    selectedView: IMockView | null = null;

    readonly groups = MOCK_METHOD_GROUPS;
    readonly popular = POPULAR_MOCK_METHODS;
    readonly templates = MOCK_TEMPLATES;
    private lastKey = 0;

    constructor(
        private cd: ChangeDetectorRef,
        private elementRef: ElementRef<HTMLElement>,
        private generalCS: GeneralCS,
        private ns: NotificationCS,
    ) {
    }

    /** The mocks of the test case, as saved. */
    setMocks(mocks: ITestCaseMock[]) {
        this.drafts = (mocks || []).filter(mock => !!mock).map(mock => ({
            key: ++this.lastKey,
            method: (typeof mock.method === 'string' ? mock.method : mock.method?.id) || null,
            args: (mock.conditionArr || []).map(condition => this.argDraft(conditionToText(condition))),
            answer: answerToText(mock),
            fails: mock.mockReturnType === ETestCaseMockConditionType.error,
            times: mock.times ? String(mock.times) : '',
        }));
        this.select(this.drafts[0] || null);
    }

    /** The mocks to save, or the first thing which stops them : the mock with it gets selected. */
    collect(): { mocks: ITestCaseMock[] | null; error?: string } {
        this.refresh();
        const bad = this.views.find(view => !!view.error);
        if (bad) {
            this.select(bad.draft);
            return {
                mocks: null,
                error: `Mock ${bad.index + 1} : ${bad.error}`,
            };
        }
        return {
            mocks: this.views.map(view => ({
                method: view.draft.method,
                conditionArr: view.args.map(arg => toCondition(arg.value, arg.draft.text)),
                ...(view.fails ? toErrorAnswer(view.answer, view.draft.answer) : toAnswer(view.answer, view.draft.answer)),
                ...(view.times ? { times: view.times } : {}),
            })),
        };
    }

    // ── list ──

    select(draft: IMockDraft | null) {
        this.selected = draft;
        this.refresh();
    }

    addBlank() {
        this.insert({
            key: ++this.lastKey,
            method: null,
            args: [],
            answer: '',
            fails: false,
            times: '',
        });
    }

    addFromTemplate(template: IMockTemplate) {
        this.insert({
            key: ++this.lastKey,
            method: template.method,
            args: template.args.map(text => this.argDraft(text)),
            answer: template.answer,
            fails: !!template.fails,
            times: '',
        });
    }

    duplicate(draft: IMockDraft) {
        this.insert({
            key: ++this.lastKey,
            method: draft.method,
            args: draft.args.map(arg => this.argDraft(arg.text)),
            answer: draft.answer,
            fails: draft.fails,
            times: draft.times,
        }, this.drafts.indexOf(draft) + 1);
    }

    remove(draft: IMockDraft) {
        const index = this.drafts.indexOf(draft);
        if (index < 0) return;
        this.drafts.splice(index, 1);
        this.select(this.drafts[Math.min(index, this.drafts.length - 1)] || null);
    }

    /** The sandbox tries the mocks from the top : the order decides which one answers. */
    move(index: number, delta: number, event: Event) {
        event.stopPropagation();
        const to = index + delta;
        if (to < 0 || to >= this.drafts.length) return;
        [this.drafts[index], this.drafts[to]] = [this.drafts[to], this.drafts[index]];
        this.refresh();
    }

    /** A mock hidden by an earlier one goes right above it, so both answer. */
    moveAbove(index: number, above: number) {
        const [draft] = this.drafts.splice(index, 1);
        this.drafts.splice(above, 0, draft);
        this.refresh();
        this.scrollToSelected();
    }

    private insert(draft: IMockDraft, at = this.drafts.length) {
        this.drafts.splice(at, 0, draft);
        this.select(draft);
        this.scrollToSelected();
    }

    // ── the selected mock ──

    changed() {
        this.refresh();
    }

    setMethod(draft: IMockDraft, id: string) {
        draft.method = id || null;
        this.refresh();
    }

    /** The call answers with a value, or fails with an error. */
    setFails(draft: IMockDraft, fails: boolean) {
        if (draft.fails === fails) return;
        draft.fails = fails;
        // What was typed for the other kind of answer is no start for this one.
        if (fails && !draft.answer.trim()) draft.answer = '{ "message": "The database is down.", "code": 503 }';
        this.refresh();
    }

    addArg(draft: IMockDraft) {
        draft.args.push(this.argDraft(''));
        this.refresh();
        setTimeout(() => {
            const fields = this.elementRef.nativeElement.querySelectorAll<HTMLTextAreaElement>('.mk-arg textarea');
            fields[fields.length - 1]?.focus();
        });
    }

    removeArg(draft: IMockDraft, index: number) {
        draft.args.splice(index, 1);
        this.refresh();
    }

    format(draft: IMockDraft) {
        const parsed = parseMockText(draft.answer);
        if (parsed.kind !== 'object' && parsed.kind !== 'array') return;
        draft.answer = JSON.stringify(parsed.value, null, 4);
        this.refresh();
    }

    useExample(draft: IMockDraft) {
        const example = mockMethodOf(draft.method)?.example;
        if (!example) return;
        draft.answer = example;
        this.refresh();
    }

    async copyCode(view: IMockView) {
        if (await this.generalCS.copyToClipboard(view.code)) this.ns.showSuccess('Copied : paste it into the mocks of a test.');
        else this.ns.showWarning('Unable to copy the mock.');
    }

    /** Rows of a text box : its lines, between min and max. */
    rowsOf(text: string, min: number, max: number): number {
        return Math.min(max, Math.max(min, (text || '').split('\n').length));
    }

    trackByDraft(index: number, view: IMockView): number {
        return view.draft.key;
    }

    trackByArg(index: number, arg: IMockArgView): number {
        return arg.draft.key;
    }

    methodOf(id: string): IMockMethod | undefined {
        return mockMethodOf(id);
    }

    // ── reading the drafts ──

    private argDraft(text: string): IMockArgDraft {
        return {
            key: ++this.lastKey,
            text,
        };
    }

    private scrollToSelected() {
        setTimeout(() => this.elementRef.nativeElement.querySelector('.mk-card.on')?.scrollIntoView({ block: 'nearest' }));
    }

    private refresh() {
        this.views = this.drafts.map((draft, index) => this.viewOf(draft, index));
        for (const view of this.views) {
            if (view.error || view.warning) continue;
            const earlier = this.views.find(other => other.index < view.index && !other.error && other.draft.method === view.draft.method && this.answersFirst(other, view));
            if (!earlier) continue;
            view.hiddenBy = earlier.index;
            view.warning = `Never answers : mock ${earlier.index + 1} answers these calls first. Move this one above it.`;
        }
        this.selectedView = this.views.find(view => view.draft === this.selected) || null;
        this.cd.markForCheck();
    }

    /**
     * Every call `later` answers is answered by `earlier` first : its conditions, fewer or the same, cover the ones of
     * `later`. A mock which answers a number of calls only lets the next one answer once it is used up.
     */
    private answersFirst(earlier: IMockView, later: IMockView): boolean {
        if (earlier.times || earlier.args.length > later.args.length) return false;
        return earlier.args.every((arg, i) => conditionCovers(arg.value, later.args[i].value));
    }

    private viewOf(draft: IMockDraft, index: number): IMockView {
        const method = mockMethodOf(draft.method);
        const args = draft.args.map((arg, i) => this.argView(arg, i, method));
        const answer = parseMockText(draft.answer);
        const next = draft.args.length;
        let nextArg = '';
        if (method && next < method.args.length) nextArg = `Only when the ${ordinal(next + 1)} argument (${method.args[next]}) is…`;
        else if (!method && next < 3) nextArg = `Only when the ${ordinal(next + 1)} argument is…`;

        let answerProblem: string;
        let answerWarning: string;
        if (answer.kind === 'invalid') answerProblem = `Not valid : ${answer.error}`;
        else if (draft.fails && answer.kind === 'object' && answer.value.code !== undefined && (typeof answer.value.code !== 'number' || answer.value.code < 100 || answer.value.code > 599)) answerWarning = 'code is a status of HTTP, a number from 100 to 599 : 500 is used otherwise.';
        else if (!draft.fails && method?.stream && answer.kind !== 'array' && answer.kind !== 'empty' && answer.kind !== 'null') answerWarning = `${method.short} sends each item of an array to its callback : answer with an array.`;
        const counted = timesOf(draft.times);

        const argProblem = args.find(arg => !!arg.problem);
        let error: string;
        if (!method) error = 'Pick the g.sys call it answers.';
        else if (argProblem) error = `${argProblem.ordinal} argument : ${argProblem.problem}`;
        else if (answerProblem) error = `The answer is not valid : ${answer.error}`;
        else if (counted.error) error = `How many calls : ${counted.error}`;

        const argWarning = args.find(arg => !!arg.warning);
        return {
            draft,
            index,
            method,
            icon: MOCK_METHOD_GROUPS.find(group => group.label === method?.group)?.icon || 'fas fa-question',
            args,
            nextArg,
            answer,
            fails: draft.fails,
            times: counted.times,
            timesProblem: counted.error,
            answerType: draft.fails ? 'error' : this.typeLabel(answer, 'null'),
            answerHint: draft.fails ? this.errorHint(answer) : this.answerHint(answer, method),
            answerProblem,
            answerWarning,
            answerPlaceholder: draft.fails
                ? 'The message of the error : The database is down.\nor an error : { "message": "The database is down.", "code": 503 }\nor a list of errors.'
                : method?.example
                    ? `For example :\n${method.example}`
                    : 'JSON or plain text : [{ "_id": 1 }], { "ok": true }, "text", 42, true. Empty answers null.',
            canFormat: answer.kind === 'object' || answer.kind === 'array',
            whenLine: args.length ? args.map(arg => this.whenOf(arg)).join(' · ') : 'any call',
            returnLine: `${draft.fails ? 'fails : ' : ''}${shortMockValue(answer)}${counted.times ? ` · ${counted.times} call${counted.times === 1 ? '' : 's'}` : ''}`,
            answerLine: shortMockValue(answer),
            code: method && !error ? codeMockText(method.short, args.map(arg => arg.value), answer, draft.fails, counted.times) : '',
            hiddenBy: null,
            error,
            warning: argWarning ? `${argWarning.ordinal} argument : ${argWarning.warning}` : answerWarning,
        };
    }

    private argView(draft: IMockArgDraft, i: number, method: IMockMethod | undefined): IMockArgView {
        const name = method ? method.args[i] || 'not passed' : `argument ${i + 1}`;
        const value = parseMockText(draft.text);
        let problem: string;
        let warning: string;
        if (method && i >= method.args.length) {
            const count = method.args.length === 1 ? 'one argument' : `${method.args.length} arguments`;
            problem = `The sandbox hands ${method.short} ${count}, so a condition on the ${ordinal(i + 1)} never matches. Remove it.`;
        } else if (value.kind === 'empty') {
            problem = 'Empty. Write the value it must have, or remove the condition.';
        } else if (value.kind === 'invalid') {
            problem = `Not valid : ${value.error}`;
        } else if (value.kind === 'null') {
            problem = 'null checks nothing. Remove the condition to accept any value.';
        }
        return {
            draft,
            name,
            ordinal: ordinal(i + 1),
            value,
            typeLabel: this.typeLabel(value, 'empty'),
            placeholder: this.argPlaceholder(name),
            hint: this.argHint(value, name),
            problem,
            warning,
        };
    }

    private typeLabel(value: IMockValue, empty: string): string {
        if (value.kind === 'empty') return empty;
        if (value.kind === 'invalid') return 'not valid';
        if (value.kind === 'array') return `array · ${value.value.length}`;
        return value.kind;
    }

    private argHint(value: IMockValue, name: string): string {
        const passed = name === 'getFullResponse' ? ' A call which does not pass it never matches.' : '';
        if (value.kind === 'object') return `Matches when ${name} has these keys with these values, inside objects too. Its other keys do not matter.`;
        if (value.kind === 'array') return `Matches when ${name} is an array whose items have these keys and values, in order.`;
        if (value.kind === 'text') return `${name} must be exactly this text.${passed}`;
        if (value.kind === 'number' || value.kind === 'boolean') return `${name} must be ${value.value}.${passed}`;
        return '';
    }

    private argPlaceholder(name: string): string {
        if (name === 'query') return '{ "collection": "orders" }';
        if (name === 'getFullResponse') return 'true';
        if (['name', 'keys', 'eventName', 'fromSecretName'].includes(name)) return '"a-name"';
        return '{ "key": "value" }';
    }

    private answerHint(value: IMockValue, method: IMockMethod | undefined): string {
        const items = (n: number) => `${n} item${n === 1 ? '' : 's'}`;
        if (value.kind === 'empty') return 'Nothing typed : the call answers null.';
        if (value.kind === 'array' && method?.stream) return `Each of the ${items(value.value.length)} goes to the callback, one by one.`;
        if (value.kind === 'array') return `The call answers this array of ${items(value.value.length)}.`;
        if (value.kind === 'object') return 'The call answers this object.';
        if (value.kind === 'text') return 'The call answers this text.';
        if (value.kind === 'invalid') return '';
        return `The call answers ${toJs(value.value)}.`;
    }

    private errorHint(value: IMockValue): string {
        if (value.kind === 'empty' || value.kind === 'null') return 'Nothing typed : the call fails with an error which says a mock failed it.';
        if (value.kind === 'array') return `The call fails with these ${value.value.length} errors, as the API would.`;
        if (value.kind === 'object') return `The call fails with this error${value.value.code === undefined ? ' (code 500)' : ''}, as the API would. With the whole answer asked for, it says success false.`;
        if (value.kind === 'invalid') return '';
        return 'The call fails with this message (code 500), as the API would.';
    }

    private whenOf(arg: IMockArgView): string {
        if (arg.value.kind === 'object') {
            const entries = Object.keys(arg.value.value).map(key => `${key}: ${toJs(arg.value.value[key])}`);
            return `${arg.name} has ${entries.join(', ') || 'any key'}`;
        }
        return `${arg.name} = ${shortMockValue(arg.value)}`;
    }
}
