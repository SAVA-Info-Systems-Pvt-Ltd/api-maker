import mongoose = require('mongoose');
import ST from '../../SettingsTest';

class CustomerStr {
    public isLoaded: boolean = true;
    public schema: mongoose.Schema;
    public modelName = 'customers_strs'; // keep it ending with s otherwise reset cache will not work.

    public async load() {
        if (ST.mongooseModels.customersStrs) return; // model already loaded so no need to load it again.
        this.schema = <any>new mongoose.Schema({
            _id: {},
            first_name: { type: String },
            last_name: { type: String },
        }, { versionKey: false });
        ST.mongooseModels.customersStrs = ST.mongooseConnection.model(this.modelName, <any>this.schema);
        await this.createIndexes(this.schema);
    }

    private createIndexes(schema: mongoose.Schema) {
    }
}

const temp = new CustomerStr();
export default temp;
