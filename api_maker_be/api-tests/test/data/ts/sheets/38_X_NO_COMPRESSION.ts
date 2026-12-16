import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'X NO COMPRESSION',
    settings: {
        ins: ['mongodb', 'mysql_8', 'mariadb', 'postgresql'],
        db: 'inventory',
        col: 'customers',
        method: 'post',
    },
    tabs: [
        {
            id: 'COMMON',
            tabSettings: {
                col: 'customers',
                method: 'post',
            },
            tests: [
                {
                    No: 3167,
                    Id: '1',
                    TestName: 'Instance API x-no-compression test',
                    Method: 'get',
                    Headers: {
                        'accept-encoding': 'gzip',
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `console.log(resp.headers);`,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'NEGATIVE_TESTING',
            tabSettings: {
                col: 'customers',
                method: 'post',
            },
            tests: [],
        },
        {
            id: 'MONGODB',
            tabSettings: {
                ins: 'mongodb',
                col: 'customers',
                method: 'post',
            },
            tests: [],
        },
    ],
};

export default data;
