import mongoose = require('mongoose');
import ST from '../../SettingsTest';

class Cp {
    public isLoaded: boolean = true;
    public schema: mongoose.Schema;
    public modelName = 'cps'; // keep it ending with s otherwise reset cache will not work.

    public async load() {
        if (ST.mongooseModels.cps) return; // model already loaded so no need to load it again.
        this.schema = <any>new mongoose.Schema({
            id: {
                type: Number,
                required: true,
            },
            name: {
                type: String,
                required: true,
            },
            branch_id: {
                type: Number,
                required: true,
            },
        }, { versionKey: false });

        ST.mongooseModels.cps = ST.mongooseConnection.model(this.modelName, <any>this.schema);
        await this.createIndexes(this.schema);
    }

    private createIndexes(schema: mongoose.Schema) {

    }
}

const temp = new Cp();
export default temp;
