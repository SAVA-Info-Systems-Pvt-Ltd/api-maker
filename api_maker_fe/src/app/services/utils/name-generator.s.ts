import { Injectable } from '@angular/core';
import { INameGeneratorPart } from '../../interfaces/shared/INameGeneratorPart';

/**
 * Generates the default value of the "name" property.
 * "name" is used as the folder name in git, so it has to be unique per user and short enough to keep git paths small.
 * Keep this logic same as "NameGeneratorUtils.ts" of backend.
 */
@Injectable({ providedIn: 'root' })
export class NameGeneratorS {
    private maxPartLength = 6;
    private maxCollectionLength = 22; // Collection identifies the item the most, so it is allowed to be longer.
    private separator = '_';

    /**
     * Builds a name from a short prefix of every given part.
     * ex: ['mongodb', 'auth_testing', 'default'] => "mongod_auth_t_default"
     * Empty and null parts are skipped, so it can be called with optional levels.
     * @param parts Give a string to use default max length, or [value, maxLength] to give its own max length.
     */
    public generate(parts: INameGeneratorPart[], existingNames: string[] = []) {
        const shortParts = (parts || [])
            .map(o => Array.isArray(o) ? o : <INameGeneratorPart>[o, this.maxPartLength])
            .filter(o => !!o[0])
            .map(o => this.shortenPart(<string>o[0], <number>o[1]));

        const baseName = shortParts.join(this.separator);
        if (!baseName) return '';

        return this.makeUnique(baseName, existingNames);
    }

    /**
     * Parts of an item which is identified by instance, database & collection.
     * Full collection name is kept when it is not too long, because it identifies the item the most.
     */
    public getInstanceParts(instanceName: string, databaseName: string, collectionName: string, apiName?: string): INameGeneratorPart[] {
        return [
            instanceName,
            databaseName,
            [collectionName, this.maxCollectionLength],
            apiName,
        ];
    }

    /**
     * Adds a numeric suffix until name is not used by any other item of same user.
     * Uniqueness is also enforced by a unique index in db, this is just to give user a usable default value.
     */
    public makeUnique(baseName: string, existingNames: string[] = []) {
        const existingNamesMap = {};
        for (const nameTemp of existingNames || []) if (nameTemp) existingNamesMap[nameTemp] = true;

        if (!existingNamesMap[baseName]) return baseName;

        let counter = 2;
        while (existingNamesMap[`${baseName}${this.separator}${counter}`]) counter++;
        return `${baseName}${this.separator}${counter}`;
    }

    /**
     * Removes chars which are not allowed in folder name and keeps only small prefix of the value.
     */
    private shortenPart(part: string, maxLength: number) {
        const cleanPart = (part || '').trim().replace(/[^a-zA-Z0-9 _-]/g, ''); // Keep it same as "am://base/name" validator.
        return cleanPart.substring(0, maxLength || this.maxPartLength);
    }
}
