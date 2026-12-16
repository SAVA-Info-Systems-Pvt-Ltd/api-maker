import mongoose = require('mongoose');
import ST from '../../SettingsTest';

class Csc {
    public isLoaded: boolean = true;
    public schema: mongoose.Schema;
    public modelName = 'cscs'; // keep it ending with s otherwise reset cache will not work.

    public async load() {
        if (ST.mongooseModels.cscs) return; // model already loaded so no need to load it again.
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
            cp_id: {
                type: Number,
                required: true,
            },
        }, { versionKey: false });

        ST.mongooseModels.cscs = ST.mongooseConnection.model(this.modelName, <any>this.schema);
        await this.createIndexes(this.schema);
    }

    private createIndexes(schema: mongoose.Schema) {

    }
}

const temp = new Csc();
export default temp;
