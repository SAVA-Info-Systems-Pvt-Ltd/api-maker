import mongoose = require('mongoose');
import ST from '../../SettingsTest';

class Customer {
    public isLoaded: boolean = true;
    public schema: mongoose.Schema;
    public modelName = 'customers'; // keep it ending with s otherwise reset cache will not work.

    public async load() {
        if (ST.mongooseModels.customers) return; // model already loaded so no need to load it again.
        this.schema = <any>new mongoose.Schema({
            customer_id: {
                type: Number,
                required: true,
            },
            first_name: {
                type: String,
                required: true,
            },
            phone: {
                type: Number,
                required: true,
            },
            last_name: {
                type: String,
                required: true,
            },
            last_update: {
                type: Date,
                required: true,
            },
            pincode: {
                type: Number,
                required: true,
            },
            shipping_id: { type: Number },
        }, { versionKey: false });

        ST.mongooseModels.customers = ST.mongooseConnection.model(this.modelName, <any>this.schema);
        await this.createIndexes(this.schema);
    }

    private createIndexes(schema: mongoose.Schema) {

    }
}

const temp = new Customer();
export default temp;
