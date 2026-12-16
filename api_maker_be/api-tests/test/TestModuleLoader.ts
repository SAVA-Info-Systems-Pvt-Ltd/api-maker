import SettingsTest from '../SettingsTest';

// services
import SitesApiService from './services/SitesApiService';

// db utils
import MongodbTestDataUtils from './Utils/db/MongodbTestDataUtils';
import MysqlTestDataUtils from './Utils/db/MysqlMariaTestDataUtils';
import PostgreSqlTestDataUtils from './Utils/db/PostgreSqlTestDataUtils';

// utils
import TestUtils from './Utils/TestUtils';
import DbRestartTestUtils from './Utils/DbRestartTestUtils';
import GitServerTestUtils from './Utils/GitServerTestUtils';

class SandboxModuleLoader {
    public m = {
        SettingsTest,

        // services
        SitesApiService,

        // utils
        TestUtils,
        DbRestartTestUtils,
        GitServerTestUtils,

        // db utils
        MongodbTestDataUtils,
        MysqlMariaTestDataUtils: MysqlTestDataUtils,
        PostgreSqlTestDataUtils,
    };

    loadPackageJsonSettings() {
    }

    async loadAll() {
        this.loadPackageJsonSettings();
        this.m.SettingsTest.ML = this;
    }
}

const temp = new SandboxModuleLoader();
export default temp;
