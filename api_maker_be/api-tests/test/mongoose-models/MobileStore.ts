import mongoose = require('mongoose');
import ST from '../../SettingsTest';

class MobileStore {
    public isLoaded: boolean = true;
    public schema: mongoose.Schema;
    public modelName = 'mobile_stores'; // keep it ending with s otherwise reset cache will not work.

    public async load() {
        if (ST.mongooseModels.mobileStores) return; // model already loaded so no need to load it again.
        this.schema = <any>new mongoose.Schema({
            name: { type: String },
        }, { versionKey: false });

        ST.mongooseModels.mobileStores = ST.mongooseConnection.model(this.modelName, <any>this.schema);
        await this.createIndexes(this.schema);
    }

    private createIndexes(schema: mongoose.Schema) {
    }
}

const temp = new MobileStore();
export default temp;
