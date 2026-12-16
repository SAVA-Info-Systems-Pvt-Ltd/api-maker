import * as _ from 'lodash';
import { IBaseClass } from '../src/app/interfaces/shared/IBaseClass';
import { ISchema } from '../src/app/interfaces/shared/models/ISchema';
import { ISchemaProperty } from '../src/assets/schema-types/types';

/**
 * Get value by traversing into schema from given dotted path.
 * We might have array in schema and user provides only dot in path
 * It will return undefined, string, object
 * It will not return array
 */
class GetValueFromSchema implements IBaseClass {
    public isLoaded: boolean = true;

    main(schema: Readonly<ISchema>, path: string) {
        if (!schema) return;
        path = path || '';
        return this.process(<any>schema.properties, path.split('.'));
    }

    private process(propertiesObj: Readonly<ISchemaProperty>, paths: string[]) {
        if (!paths.length) return;
        if (!propertiesObj) return;
        if (typeof propertiesObj !== 'object') return;

        const path: string = paths.shift();
        propertiesObj = <any>_.get(propertiesObj, path);

        if (Array.isArray(propertiesObj)) propertiesObj = propertiesObj[0];
        // propertiesObj = Array.isArray(propertiesObj) && propertiesObj.length ? propertiesObj[0] : propertiesObj; // doesn't seems required

        if (paths.length) return this.process(propertiesObj, paths);
        else return propertiesObj;
    }
}

const temp = new GetValueFromSchema();
export default temp;
