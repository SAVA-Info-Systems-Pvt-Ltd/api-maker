import mongoose = require('mongoose');
import ST from '../../SettingsTest';

class ArrayOperationsTest {
    public isLoaded: boolean = true;
    public schema: mongoose.Schema;
    public modelName = 'array_operation_tests'; // keep it ending with s otherwise reset cache will not work.

    public async load() {
        if (ST.mongooseModels.arrayOperationsTests) return; // model already loaded so no need to load it again.
        this.schema = <any>new mongoose.Schema({
            customer_id: {
                type: Number,
                required: true,
            },
            ages: [{
                age: {
                    type: Number,
                    required: true,
                },
                birth_year: {
                    type: Number,
                    required: true,
                },
                country_id: { type: String },
            }],
            hobbies: { type: Array },
            distances: { type: Array },
            address: { type: String },
        }, { versionKey: false });

        ST.mongooseModels.arrayOperationsTests = ST.mongooseConnection.model(this.modelName, <any>this.schema);
        await this.createIndexes(this.schema);
    }

    private createIndexes(schema: mongoose.Schema) {
    }
}

const temp = new ArrayOperationsTest();
export default temp;
