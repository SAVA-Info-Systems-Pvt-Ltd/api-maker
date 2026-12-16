import mongoose = require('mongoose');
import ST from '../../SettingsTest';

class Product {
    public isLoaded: boolean = true;
    public schema: mongoose.Schema;
    public modelName = 'products'; // keep it ending with s otherwise reset cache will not work.

    public async load() {
        if (ST.mongooseModels.products) return; // model already loaded so no need to load it again.
        this.schema = <any>new mongoose.Schema({
            id: {
                type: Number,
                required: true,
            },
            name: {
                type: String,
                required: true,
            },
            description: { type: String },
            image_url: { type: String },
            price: {
                type: Number,
                required: true,
            },
            category_id: {
                type: Number,
                required: true,
            },
            owner_id: {
                type: Number,
                required: true,
            },
            created_at: { type: Date },
            status: {
                type: Boolean,
                required: true,
                default: 1,
            },
            quantity: { type: Number },
            attributes: {
                color: { type: Array },
                size: { type: Number },
            },
            shipping: {
                isFreeShipping: { type: Boolean },
                uspsShipping: {
                    withInCity: { type: Number },
                    outSideCity: { type: Number },
                },
            },
        }, { versionKey: false });

        ST.mongooseModels.products = ST.mongooseConnection.model(this.modelName, <any>this.schema);
        await this.createIndexes(this.schema);
    }

    private createIndexes(schema: mongoose.Schema) {
    }
}

const temp = new Product();
export default temp;
