import { Connection } from 'mysql2';
import S from '../../Settings';
import { EInstanceType } from '../app/enums/shared/EInstanceType';
import { IMySqlSavedRes } from '../app/interfaces/shared/db/mysql/IMySqlSavedRes';
import { IBaseClass } from '../app/interfaces/shared/IBaseClass';
import { IInstance } from '../app/interfaces/shared/models/IInstance';
import { IInstanceProps } from '../assets/schema-types/InterfaceProps';

/**
 * Runs the SQL of the test data on the MySQL and MariaDB instances. Every query gets a connection of its own.
 */
class MysqlUtils implements IBaseClass {
    public isLoaded: boolean = true;
    private mariadbProtocol: string = 'mariadb://';
    private mysqlProtocol: string = 'mysql://';

    private connectToClient(instance: IInstance): Promise<Connection> {
        const mysql2 = require('mysql2');
        return new Promise(async (resolve, reject) => {
            try {
                let connectionString: string = await S.ML.m.GeneralUtils.getConnectionStringFromInstance(instance, IInstanceProps.connectionString);
                if (!connectionString) {
                    reject(new Error(`Connection string not found in instance '${instance.name || ''}'.`));
                    return;
                }
                connectionString = S.ML.m.EncodePassInConnectionString.main(connectionString);

                if (instance.type === EInstanceType.MARIA_DB && connectionString.startsWith(this.mariadbProtocol)) connectionString = connectionString.replace(this.mariadbProtocol, this.mysqlProtocol);
                const connection: Connection = mysql2.createConnection(this.getConnectionOptions(connectionString));
                connection.config.password = decodeURIComponent(connection.config.password);
                connection.on('error', (e) => S.logger.log(e)); // a server going down would crash the test process.

                connection.connect(function(err) {
                    if (err) reject(err);
                    else resolve(connection);
                });
            } catch (e) {
                reject(e);
            }
        });
    }

    /**
     * The connection string as mysql2 options, without the "query attributes" capability.
     *
     * No query here sends query attributes, but when the server supports them (MySQL 8.0.23+) mysql2 sizes every
     * COM_QUERY packet with a dry run on a mock buffer, and building that mock copies a no-op over each of the ~100
     * Buffer methods : ~10% of the CPU of a whole API call. Without the capability the packet is built directly and the
     * SQL sent is byte for byte the same. The capability is agreed on in the handshake, so it has to be left out when
     * the connection is created. A flags value given in the connection string is kept as it is.
     */
    public getConnectionOptions(connectionString: string): any {
        let userFlags: string[] = [];
        try {
            const flagsParam = new URL(connectionString).searchParams.get('flags');
            if (flagsParam) {
                let parsed: any;
                try {
                    parsed = JSON.parse(flagsParam); // mysql2 reads every url param as JSON first, as a string otherwise.
                } catch (e) {
                    parsed = flagsParam;
                }
                userFlags = (Array.isArray(parsed) ? parsed : String(parsed).split(',')).map(flag => String(flag).trim().toUpperCase()).filter(flag => flag);
            }
        } catch (e) {
            return connectionString; // not something URL can read : hand it to mysql2 exactly like before.
        }

        const queryAttributesFlag = 'CLIENT_QUERY_ATTRIBUTES';
        if (userFlags.indexOf(queryAttributesFlag) === -1 && userFlags.indexOf(`-${queryAttributesFlag}`) === -1) userFlags.push(`-${queryAttributesFlag}`);
        return {
            uri: connectionString,
            flags: userFlags,
        };
    }

    private closeClient(client: Connection) {
        setTimeout(() => {
            try {
                // client.end is giving "Error: This socket has been ended by the other party" so the connection is destroyed.
                if (client) {
                    client.destroy();
                    client.removeAllListeners('close');
                    client.removeAllListeners('error');
                }
            } catch (e) {
            }
        }, 0);
    }

    /**
     * mysql & mysql2 drivers are not supporting delimiter syntax. so we can not create functions.
     * @param instance
     * @param query
     * @param _canShareShared not used : every query has a connection of its own.
     */
    public async executeQuery(instance: IInstance, query: string, _canShareShared: boolean): Promise<any> {
        const client = await this.connectToClient(instance);
        try {
            const [result]: [IMySqlSavedRes, any] = <any>await this.getPromiseConnection(client).query(query);
            this.closeClient(client);
            return result;
        } catch (e) {
            this.closeClient(client);
            throw e;
        }
    }

    /**
     * connection.promise() builds a new wrapper (an EventEmitter) on every call. The wrapper holds nothing but the
     * connection, so one per connection is kept and reused.
     */
    private getPromiseConnection(client: Connection & { $$$$_promiseConnection?: any }) {
        return client.$$$$_promiseConnection || (client.$$$$_promiseConnection = client.promise());
    }

    public async createDatabase(instance: IInstance, database: string) {
        const query = `create database if not exists ${database}`;
        await this.executeQuery(instance, query, false);
        return true;
    }
}

const temp = new MysqlUtils();
export default temp;
