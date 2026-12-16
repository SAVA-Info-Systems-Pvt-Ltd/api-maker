import * as path from 'path';

const appRoot = path.resolve(__dirname);
require('dotenv').config({ path: path.join(appRoot, '.envTestCases') });

require('./apis/RunAllSheets');
