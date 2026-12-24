import { EAPIId } from '../../../enums/shared/EAPIId';
import { ETestCaseMockConditionType } from '../../../enums/shared/ETestCaseMockConditionType';
import { ETestCaseType } from '../../../enums/shared/ETestCaseType';
import { IModelBase } from './IModelBase';

export interface IAmTestCase extends IModelBase {
    name: string;
    testCaseCode: string; // monaco editor code will be in this.
    /** The language the test case is written in : TypeScript when absent. */
    codeLanguage?: string;
    /** The runtime which runs it : the one of the settings of the account for its language when absent. */
    codeRuntime?: string;
    testCaseCodeJS: string; // JS code transpiled from TS
    testCaseCodeMap: string;

    testCaseType: ETestCaseType;
    customApiName?: string;
    utilityClassName?: string;
    /** The folder of that class (cloud/), which tells two classes of one name apart. */
    utilityClassFolderPath?: string;

    testCaseDescription: string;
    user: string; // _id of IUser
    mocks: ITestCaseMock[];

    // calculated property
    hasStackError: boolean;
    /** Only while a small test runs in the sandbox : the calls its mocks answered. */
    mockCalls?: ITestCaseMockCallRecord[];

    // monaco calculated properties
    viewState: any;
    cursorPosition: any;
    dropdownTestItem: any; // ICustomApi | IUtilityClass
}

export type IAmTestCase_P = Partial<IAmTestCase>;
export type IAmTestCase_S = { [Property in keyof IAmTestCase_P]: 1 | -1 };
export type IAmTestCase_Any = { [Property in keyof IAmTestCase_P]: any };

export interface ITestCaseMock {
    method: EAPIId | any;
    conditionArr: ITestCaseMockCondition[];
    /** `error` : the call fails with the errors of `mockReturnValue` (a message, or the JSON of an error or a list). */
    mockReturnType: ETestCaseMockConditionType;
    mockReturnValue: any;
    /** The mock answers this many calls, then the next one (or the real API) answers. Absent : every call. */
    times?: number;

    // calculated property
    _id?: string;
    /** A mock written in the test code (`mocks` next to the small test, or `g.sys.test.mock`), never saved. */
    isCodeMock?: boolean;
    /** Answer of a code mock which is a function : called with the arguments of the mocked call. Never saved. */
    mockReturnFunction?: Function;
}

/** One call a mock answered while a small test ran, for `g.sys.test.calls()`. Never saved. */
export interface ITestCaseMockCallRecord {
    method: EAPIId;
    args: any[];
}

export interface ITestCaseMockCondition {
    type: ETestCaseMockConditionType;
    value: any;

    // calculated property
    _id?: string; // calculated property
}
