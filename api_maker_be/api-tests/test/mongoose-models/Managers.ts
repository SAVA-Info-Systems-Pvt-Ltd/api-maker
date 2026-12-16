import mongoose = require('mongoose');
import ST from '../../SettingsTest';
import { EType } from '../../src/assets/schema-types/types';

class Managers {
    public isLoaded: boolean = true;
    public schema: mongoose.Schema;
    public modelName = 'managers'; // keep it ending with s otherwise reset cache will not work.

    public async load() {
        if (ST.mongooseModels.managers) return; // model already loaded so no need to load it again.
        this.schema = <any>new mongoose.Schema({
            name: { type: String },
            salary: { type: Number },
            manager_id: { type: EType.objectId },
            groups: { type: String },
        }, { versionKey: false });
        ST.mongooseModels.managers = ST.mongooseConnection.model(this.modelName, <any>this.schema);
        await this.createIndexes(this.schema);
    }

    private createIndexes(schema: mongoose.Schema) {
    }
}

const temp = new Managers();
export default temp;
