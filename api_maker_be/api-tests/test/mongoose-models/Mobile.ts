import mongoose = require('mongoose');
import ST from '../../SettingsTest';
import { EType } from '../../src/assets/schema-types/types';

class Mobile {
    public isLoaded: boolean = true;
    public schema: mongoose.Schema;
    public modelName = 'mobiles'; // keep it ending with s otherwise reset cache will not work.

    public async load() {
        if (ST.mongooseModels.mobiles) return; // model already loaded so no need to load it again.
        this.schema = <any>new mongoose.Schema({
            company_id: {
                type: EType.objectId,
                required: true,
            },
            model: { type: String },
        }, { versionKey: false });

        ST.mongooseModels.mobiles = ST.mongooseConnection.model(this.modelName, <any>this.schema);
        await this.createIndexes(this.schema);
    }

    private createIndexes(schema: mongoose.Schema) {
    }
}

const temp = new Mobile();
export default temp;
