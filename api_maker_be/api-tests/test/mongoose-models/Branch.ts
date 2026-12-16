import mongoose = require('mongoose');
import ST from '../../SettingsTest';

class Branch {
    public isLoaded: boolean = true;
    public schema: mongoose.Schema;
    public modelName = 'branches'; // keep it ending with s otherwise reset cache will not work.

    public async load() {
        if (ST.mongooseModels.branches) return; // model already loaded so no need to load it again.
        this.schema = <any>new mongoose.Schema({
            id: {
                type: Number,
                required: true,
            },
            name: {
                type: String,
                required: true,
            },
        }, { versionKey: false });

        ST.mongooseModels.branches = ST.mongooseConnection.model(this.modelName, <any>this.schema);
        await this.createIndexes(this.schema);
    }

    private createIndexes(schema: mongoose.Schema) {

    }
}

const temp = new Branch();
export default temp;
