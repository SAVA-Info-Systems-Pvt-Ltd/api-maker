import mongoose = require('mongoose');
import ST from '../../SettingsTest';
import { EType } from '../../src/assets/schema-types/types';

class MobileCompany {
    public isLoaded: boolean = true;
    public schema: mongoose.Schema;
    public modelName = 'mobile_companies'; // keep it ending with s otherwise reset cache will not work.

    public async load() {
        if (ST.mongooseModels.mobileCompanies) return; // model already loaded so no need to load it again.
        this.schema = <any>new mongoose.Schema({
            store: {
                type: EType.objectId,
                required: true,
            },
            name: { type: String },
        }, { versionKey: false });

        ST.mongooseModels.mobileCompanies = ST.mongooseConnection.model(this.modelName, <any>this.schema);
        await this.createIndexes(this.schema);
    }

    private createIndexes(schema: mongoose.Schema) {
    }
}

const temp = new MobileCompany();
export default temp;
