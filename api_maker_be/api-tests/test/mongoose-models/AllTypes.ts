import mongoose = require('mongoose');
import ST from '../../SettingsTest';

/** One document with a field of every BSON type API Maker meets, for the index tests. */
class AllTypes {
    public isLoaded: boolean = true;
    public schema: mongoose.Schema;
    public modelName = 'all_types'; // keep it ending with s otherwise reset cache will not work.

    public async load() {
        if (ST.mongooseModels.allTypes) return; // model already loaded so no need to load it again.
        this.schema = <any>new mongoose.Schema({
            t_string: { type: String },
            t_number: { type: Number },
            t_double: { type: Number },
            t_boolean: { type: Boolean },
            t_date: { type: Date },
            t_object_id: { type: mongoose.Schema.Types.ObjectId },
            t_array: { type: [String] },
            t_object: {
                city: { type: String },
                zip: { type: Number },
            },
            t_mixed: { type: mongoose.Schema.Types.Mixed },
            t_buffer: { type: Buffer },
            t_decimal: { type: mongoose.Schema.Types.Decimal128 },
            t_null: { type: mongoose.Schema.Types.Mixed },
        }, { versionKey: false });

        ST.mongooseModels.allTypes = ST.mongooseConnection.model(this.modelName, <any>this.schema);
        await this.createIndexes(this.schema);
    }

    private createIndexes(schema: mongoose.Schema) {
    }
}

const temp = new AllTypes();
export default temp;
