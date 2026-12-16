import mongoose = require('mongoose');
import ST from '../../SettingsTest';

class Country {
    public isLoaded: boolean = true;
    public schema: mongoose.Schema;
    public modelName = 'countries'; // keep it ending with s otherwise reset cache will not work.

    public async load() {
        if (ST.mongooseModels.countries) return; // model already loaded so no need to load it again.
        this.schema = <any>new mongoose.Schema({
            id: {
                type: Number,
                required: true,
            },
            country_name: { type: String },
        }, { versionKey: false });
        ST.mongooseModels.countries = ST.mongooseConnection.model(this.modelName, <any>this.schema);
        await this.createIndexes(this.schema);
    }

    private createIndexes(schema: mongoose.Schema) {
    }
}

const temp = new Country();
export default temp;
