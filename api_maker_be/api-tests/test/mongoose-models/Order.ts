import mongoose = require('mongoose');
import ST from '../../SettingsTest';

class Order {
    public isLoaded: boolean = true;
    public schema: mongoose.Schema;
    public modelName = 'orders'; // keep it ending with s otherwise reset cache will not work.

    public async load() {
        if (ST.mongooseModels.orders) return; // model already loaded so no need to load it again.
        this.schema = <any>new mongoose.Schema({
            id: {
                type: Number,
                required: true,
            },
            customer_id: {
                type: Number,
                required: true,
            },
            total: { type: Number },
            product_id: { type: Number },
            pincode: { type: Number },
            shipping_id: { type: Number },
        }, { versionKey: false });

        ST.mongooseModels.orders = ST.mongooseConnection.model(this.modelName, <any>this.schema);
        await this.createIndexes(this.schema);
    }

    private createIndexes(schema: mongoose.Schema) {
    }
}

const temp = new Order();
export default temp;
