import S from '../../../Settings';
import ST from '../../../SettingsTest';

/** A picture of one pixel, as PNG : bytes which are no UTF-8, so no text can stand for them on the way. */
export const PIXEL_PNG_BASE64 = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';

class Body10 {
    /**
     * 19_CUSTOM_APIS : a proxy of files, as `chat-file` of SAVA is : public, on the native process, its code leaves the
     * bytes of a picture (a `Buffer`) as `g.res.output`, under `g.res.contentType` OCTET_STREAM and with headers of its
     * own. `?kind=` names another kind of content, and `?returned=true` returns the bytes instead.
     */
    bytesAsTheAnswer() {
        return {
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'bytesAsTheAnswer',
                    label: 'bytesAsTheAnswer',
                    path: '/bytesAsTheAnswer',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.GET,
                    apiAccessType: T.EAPIAccessType.IS_PUBLIC,
                    authProviders: [],
                    runOnNativeProcess: true,
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    const picture = Buffer.from('${PIXEL_PNG_BASE64}', 'base64');
                    g.res.statusCode = <any>200;
                    g.res.contentType = <T.EContentType>(g.req.query.kind || T.EContentType.OCTET_STREAM);
                    g.res.headers = {
                        'Content-Type': 'image/png',
                        'Content-Disposition': "inline; filename*=UTF-8''a%20b.png",
                        'Cache-Control': 'public, max-age=31536000, immutable',
                    };
                    if (g.req.query.returned === 'true') return picture;
                    g.res.output = picture;
                }
                module.exports = main;
            `,
        };
    }

    /**
     * 51_CONCURRENCY_CONTROL : the schema of the tickets of the sheet : `version` is the column which says which version
     * of a row somebody read, and gets a new value at every save.
     */
    ticketsWithAVersion() {
        return {
            properties: {},
            instanceName: `${ST.g.instances.mongodb.name}`,
            databaseName: 'occ_tests',
            collectionName: 'occ_tickets',
            propertiesCode: `
                import { ISchemaType, EType } from 'types';
                import * as T from 'types';
                let schema: ISchemaType = {
                    _id: { __type: EType.objectId }, // the key a master save finds the row by
                    title: { __type: EType.string },
                    priority: { __type: EType.number },
                    version: {
                        __type: EType.number,
                        isConcurrencyControlField: true,
                        // A value no save had before : the time, and a draw for two saves of one moment. The function
                        // runs on its own (nothing of this file around it), so it uses nothing but what it is given.
                        conversions: { conversionFun: () => (Date.now() % 1000000000) * 1000 + Math.floor(Math.random() * 1000) },
                    },
                };
                let validations: T.IDataValidation[] = [];
                module.exports = { schema, validations };
            `,
            user: `${ST.g.adminUser._id}`,
        };
    }

    /**
     * 51_CONCURRENCY_CONTROL : a custom API which changes a ticket from code, by an update by id or (`master: true`)
     * by a master save. A call from code skips the check of the version unless it asks for it
     * (`skipConcurrencyControl: false`).
     */
    updateTicketFromCode() {
        return {
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'occ_update',
                    label: 'occ_update',
                    path: '/occ_update',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    const query: any = {
                        instance: '${ST.g.instances.mongodb.name}', database: 'occ_tests', collection: 'occ_tickets',
                        id: g.req.body.id, updateData: g.req.body.updateData,
                    };
                    if (g.req.body.checked) query.skipConcurrencyControl = false;
                    // A master save changes the row which has the key it is given : the same check, through the update of that row.
                    if (g.req.body.master) {
                        const { id, updateData, ...table } = query;
                        return await g.sys.db.masterSave({ ...table, saveData: { _id: id, ...updateData } });
                    }
                    return await g.sys.db.updateById(query);
                }
                module.exports = main;
            `,
        };
    }
}

export default new Body10();
