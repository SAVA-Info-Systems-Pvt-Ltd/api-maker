import { Client, ClientConfig, types } from 'pg';
import S from '../../Settings';
import { IBaseClass } from '../app/interfaces/shared/IBaseClass';
import { IInstance } from '../app/interfaces/shared/models/IInstance';
import { IInstanceProps } from '../assets/schema-types/InterfaceProps';

/**
 * Runs the SQL of the test data on the PostgreSQL instance. Every call gets a connection of its own.
 */
class PostgreSqlUtils implements IBaseClass {
    public isLoaded: boolean = true;
    public defaultTableSchema = 'public'; // if schema is not defined then, this will be default schema in which table will be there.

    constructor() {
        types.setTypeParser(20, function(val) { // fix: pg returns int8 as string nodejs
            return parseInt(val, 10);
        });
    }

    /**
     * By default, postgres tries to connect to a database with the same name as your user.
     * To prevent this default behaviour, just specify user and database: psql -U Username DatabaseName
     * https://stackoverflow.com/questions/17633422/psql-fatal-database-user-does-not-exist
     */
    private async connectToClient(instance: IInstance, dbName: string) {
        const pgParse = require('pg-connection-string');

        let connectionString: string = await S.ML.m.GeneralUtils.getConnectionStringFromInstance(instance, IInstanceProps.connectionString);
        if (!connectionString) throw new Error(`Connection string not found in instance '${instance.name || ''}'.`);
        connectionString = S.ML.m.EncodePassInConnectionString.main(connectionString);

        const config: ClientConfig = <any>pgParse.parse(connectionString);
        config.database = config.database || dbName;
        const client = new Client(config);
        await client.connect();

        // Every 'error' : when the server ends a connection (restart, failover, pg_terminate_backend), pg emits two,
        // the message of the server and then "Connection terminated unexpectedly". An 'error' event without a listener
        // is thrown : an uncaught exception.
        client.on('error', (e) => S.logger.log(e));
        return client;
    }

    private closeClient(client: Client) {
        setTimeout(async () => {
            try {
                if (client) {
                    await client.end();
                    client.removeAllListeners('error');
                }
            } catch (e) {
            }
        }, 0);
    }

    /**
     * It will separate each statement by semicolon from sqlStatements and run them one by one.
     * It is used in testing only.
     */
    public async executeManyQueryPlain(instance: IInstance, dbName: string, sqlStatements: string): Promise<any> {
        const client = await this.connectToClient(instance, dbName);
        try {
            const statements = sqlStatements.split(';');
            for (const s of statements) {
                if (s.trim()) {
                    try {
                        await client.query(s);
                    } catch (e) {
                        if (e.code !== '42P04' && e.code !== '55006') throw e;
                    }
                }
            }
            this.closeClient(client);
        } catch (e) {
            this.closeClient(client);
            throw e;
        }
    }
}

const temp = new PostgreSqlUtils();
export default temp;
