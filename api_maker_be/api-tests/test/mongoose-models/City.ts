import mongoose = require('mongoose');
import ST from '../../SettingsTest';

class City {
    public isLoaded: boolean = true;
    public schema: mongoose.Schema;
    public modelName = 'cities'; // keep it ending with s otherwise reset cache will not work.

    public async load() {
        if (ST.mongooseModels.cities) return; // model already loaded so no need to load it again.
        this.schema = <any>new mongoose.Schema({
            id: {
                type: Number,
                required: true,
            },
            state_id: { type: Number },
            city_name: { type: String },
        }, { versionKey: false });
        ST.mongooseModels.cities = ST.mongooseConnection.model(this.modelName, <any>this.schema);
        await this.createIndexes(this.schema);
    }

    private createIndexes(schema: mongoose.Schema) {
    }
}

const temp = new City();
export default temp;
