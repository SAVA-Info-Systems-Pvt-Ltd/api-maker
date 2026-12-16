/* eslint-disable no-undef */
import S from '../../Settings';
import ST from '../../SettingsTest';
import { ISheetFormat, ISheetSettings, ISheetTab } from '../interfaces/ISheetFormat';

const tabUnicode = `→ `;

function processDescribeForTab(tab: ISheetTab, sheetSettings: ISheetSettings, prefix: string) {
    describe(`${prefix}${tab.tabSettings.ins}`, () => {
        for (const test of (tab.dataRows || [])) {
            ST.ML.m.TestUtils.runSheetTest(it, sheetSettings, tab, test,
                async () => {
                // S.logger.log(`[Start]: Database cleanup.`);
                // try {
                //     await ST.ML.m.TestUtils.cleanAllDatabases.bind(ST.ML.m.TestUtils)();
                //     S.logger.log(`[Done]: Database cleanup.`);
                // } catch (e) {
                // }
                // try {
                //     await S.ML.m.RedisUtils.resetSpecificAdminKeys(S.ML.m.DH.redisInternal, ST.g.adminUser._id.toString());
                //     await S.ML.m.RedisUtils.resetSpecificAdminKeys(S.ML.m.DH.redisExternal, ST.g.adminUser._id.toString());
                // } catch (e) {
                // }
                });
        }
    });
}

function processInstances(instances: string[], tab: ISheetTab, sheetSettings: ISheetSettings) {
    describe(`${tabUnicode}${tab.id}`, () => {
        for (const ins of instances) {
            const newTab: ISheetTab = JSON.parse(JSON.stringify(tab));
            newTab.tabSettings.ins = ins;
            processDescribeForTab(newTab, sheetSettings, '  ');
        }
    });
}

/**
 * Setup database once for sheet.
 */
function desc(testGroup, allTestCases: ISheetFormat[]) {
    describe(testGroup, () => {
        // before('Setup database.', ST.ML.m.TestUtils.setAllDatabases.bind(ST.ML.m.TestUtils));
        // after('Clean database.', ST.ML.m.TestUtils.cleanAllDatabases.bind(ST.ML.m.TestUtils));

        for (const sheet of allTestCases) {
            describe(sheet.name, () => {
                const sheetSettings: ISheetSettings = getTabSettings(sheet);

                for (const tab of (sheet.tabs || [])) {
                    // if run is available in sheet settings then only that tab will run.
                    if (sheetSettings && sheetSettings.run && !sheetSettings.run[tab.id]) continue;

                    // if SETTINGS tab exists then it's settings will be applicable to entire sheet.
                    if (tab.id === ST.SETTINGS) continue;

                    // process tests by instance
                    const ins = tab.tabSettings.ins || sheetSettings.ins;
                    if (typeof ins === 'string') {
                        if (ins === '*') processInstances(Object.keys(ST.instanceNames), tab, sheetSettings);
                        else processDescribeForTab(tab, sheetSettings, tabUnicode);
                    } else if (Array.isArray(ins)) processInstances(ins, tab, sheetSettings);
                }
            });
        }
    });
}

function getTabSettings(sheet: ISheetFormat): ISheetSettings {
    for (const tab of (sheet.tabs || [])) if (tab.id === ST.SETTINGS) return tab.tabSettings;
}

(async () => {
    S.logger.log('[START] : Download test sheets.');

    // Code from local .ts sheet files.
    for (const [testGroup, groupSheets] of Object.entries(ST.sheetsTs)) {
        const allTestCases: ISheetFormat[] = ST.ML.m.TestUtils.getAllTabDataTs(groupSheets);
        desc(testGroup, allTestCases); // desc should be sync function always.
    }

    setTimeout(() => {
        run(); // When we call run, it will start executing it functions. --delay flag is required for this global run function availability.
    }); // every sheet above is read synchronously, so there is nothing left to wait for.
})();
