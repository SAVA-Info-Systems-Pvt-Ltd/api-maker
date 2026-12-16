import mongoose = require('mongoose');
import ST from '../../SettingsTest';

class State {
    public isLoaded: boolean = true;
    public schema: mongoose.Schema;
    public modelName = 'states'; // keep it ending with s otherwise reset cache will not work.

    public async load() {
        if (ST.mongooseModels.states) return; // model already loaded so no need to load it again.
        this.schema = <any>new mongoose.Schema({
            id: {
                type: Number,
                required: true,
            },
            country_id: { type: Number },
            state_name: { type: String },
        }, { versionKey: false });
        ST.mongooseModels.states = ST.mongooseConnection.model(this.modelName, <any>this.schema);
        await this.createIndexes(this.schema);
    }

    private createIndexes(schema: mongoose.Schema) {
    }
}

const temp = new State();
export default temp;
