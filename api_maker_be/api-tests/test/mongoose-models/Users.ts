import mongoose = require('mongoose');
import ST from '../../SettingsTest';

class Users {
    public isLoaded: boolean = true;
    public schema: mongoose.Schema;
    public modelName = 'users'; // keep it ending with s otherwise reset cache will not work.

    public async load() {
        if (ST.mongooseModels.users) return; // model already loaded so no need to load it again.
        this.schema = <any>new mongoose.Schema({
            user_name: { type: String },
            password: { type: String },
        }, { versionKey: false });
        ST.mongooseModels.users = ST.mongooseConnection.model(this.modelName, <any>this.schema);
        await this.createIndexes(this.schema);
    }

    private createIndexes(schema: mongoose.Schema) {
    }
}

const temp = new Users();
export default temp;
