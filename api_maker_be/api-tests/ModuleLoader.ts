import Settings from './Settings';
// algorithms
import EncodePassInConnectionString from './algorithms/EncodePassInConnectionString';
import GetValueFromSchema from './algorithms/GetValueFromSchema';
import InsertDustInString from './algorithms/InsertDustInString';
// db utils
import MysqlUtils from './src/db_utils/MysqlUtils';
import PostgreSqlUtils from './src/db_utils/PostgreSqlUtils';
// startup
import DH from './src/startup/DH';
// sandbox utils
import SEnvUtils from './src/sutils/SEnvUtils';
import SGeneralUtils from './src/sutils/SGeneralUtils';
import SProcessUtils from './src/sutils/SProcessUtils';
import UndiciUtils from './src/sutils/UndiciUtils';
// utils
import DockerUtils from './src/utils/DockerUtils';
import EncryptionUtilsAM from './src/utils/EncryptionUtilsAM';
import GeneralUtils from './src/utils/GeneralUtils';
import MongooseUtils from './src/utils/MongooseUtils';
import RedisUtils from './src/utils/RedisUtils';

/**
 * The modules of API Maker the test run uses, reached as S.ML.m.<name> by the test code and by each other.
 * They hold only what the test run calls.
 */
class ModuleLoader {
    public m = {
        Settings,

        // algorithms
        EncodePassInConnectionString,
        GetValueFromSchema,
        InsertDustInString,

        // db utils
        MysqlUtils,
        PostgreSqlUtils,

        // startup
        DH,

        // sandbox utils
        SEnvUtils,
        SGeneralUtils,
        SProcessUtils, // its constructor keeps the test process alive on an unhandled error, like in API Maker.
        UndiciUtils,

        // utils
        DockerUtils,
        EncryptionUtilsAM,
        GeneralUtils,
        MongooseUtils,
        RedisUtils,
    };

    async loadAll() {
        this.m.Settings.ML = this;
    }
}

const temp = new ModuleLoader();
export default temp;
