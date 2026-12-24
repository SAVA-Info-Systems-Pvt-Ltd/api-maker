/** What a test case tests, as its dialog offers it : a custom API or a utility class. */
export interface ITestItem {
    name?: string;
    /** The folder of a utility class. A custom API has none. */
    folderPath?: string;
}

/** The folder of a class which names none. */
const UTILITY_INITIAL = 'utils/';

/** The folder of a utility class as code imports it from there : "cloud/", however it is written. */
export function folderOfClass(folderPath: string | undefined | null): string {
    const folder = (folderPath || '').trim().replace(/^\/+|\/+$/g, '');
    return folder ? `${folder}/` : UTILITY_INITIAL;
}

/** What tells an item from every other one : the name of a custom API, the folder and the name of a utility class. */
export function testItemValue(item: ITestItem, isClass: boolean): string {
    return isClass ? `${folderOfClass(item.folderPath)}${item.name}` : (item.name || '');
}

/** The item a test case names : a class by its folder too when the test case says it, else the first one with the name. */
export function findTestItem<T extends ITestItem>(items: T[], name: string | undefined, folderPath?: string | null): T | undefined {
    const named = items.filter(item => item.name === name);
    return (folderPath && named.find(item => folderOfClass(item.folderPath) === folderOfClass(folderPath))) || named[0];
}

/** The class of a test case as it is saved. The folder is said when an other class has the same name, and taken away when none has. */
export function classOfTestCase(items: ITestItem[], chosen: ITestItem | undefined): { utilityClassName?: string; utilityClassFolderPath?: string | null; } {
    if (!chosen) return {};
    const isOneOfMany = items.filter(item => item.name === chosen.name).length > 1;
    return {
        utilityClassName: chosen.name,
        utilityClassFolderPath: isOneOfMany ? folderOfClass(chosen.folderPath) : null,
    };
}

/** The target of a test case in words : "calculateTax", "cloud/AccessUtils". */
export function targetOfTestCase(testCase: { customApiName?: string; utilityClassName?: string; utilityClassFolderPath?: string | null; }): string {
    if (testCase.customApiName) return testCase.customApiName;
    if (!testCase.utilityClassName) return '';
    return `${testCase.utilityClassFolderPath ? folderOfClass(testCase.utilityClassFolderPath) : ''}${testCase.utilityClassName}`;
}
