// @ts-ignore
import mongoose = require('mongoose');

export interface IBaseClass {
    isLoaded: boolean;
    model?: typeof mongoose.Model;
    // dataValidations?: IDataValidation[];
    modelName?: string;
}
