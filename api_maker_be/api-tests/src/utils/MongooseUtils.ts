import mongoose = require('mongoose');
import S from '../../Settings';
import { IBaseClass } from '../app/interfaces/shared/IBaseClass';

class MongooseUtils implements IBaseClass {
    public isLoaded: boolean = true;

    private static readonly maxPoolSize = 25;

    /**
     * The options API Maker uses for its own mongoose connections.
     * - connectTimeoutMS stays at the driver default : the monitor of the driver derives its socket timeout from it,
     *   so a dead monitoring socket is detected in seconds.
     * - socketTimeoutMS stays effectively unlimited : operations may legitimately run for a very long time.
     * - maxIdleTimeMS reaps sockets a burst opened but nothing needs any more.
     */
    private getConnectionOptions(): mongoose.ConnectOptions {
        return {
            connectTimeoutMS: 30000, // driver default, see above. Do NOT raise it to "allow slow queries", socketTimeoutMS is what covers those.
            socketTimeoutMS: 214748364,
            serverSelectionTimeoutMS: 30000, // driver default; kept explicit because it bounds how long a query waits while the server is Unknown.
            maxPoolSize: MongooseUtils.maxPoolSize,
            maxIdleTimeMS: 60000,
        };
    }

    /**
     * It is automatically reconnecting. So no need to write reconnecting logic.
     */
    async connect(
        connectionStr: string,
        checkReplica: boolean,
        shouldExit: boolean,
        connectionType: string,
    ): Promise<any> {
        return new Promise((resolve, reject) => {
            try {
                const connection = mongoose.createConnection(connectionStr, this.getConnectionOptions());

                connection.getClient().once('open', async () => {
                    if (checkReplica) {
                        try {
                            const session = await connection.startSession();
                            await session.startTransaction();
                            const output = await connection.db.collection('test_collection').insertMany(<any>[{ one: 'one' }], { session });
                            S.logger.log(`Replica set supported: YES`);
                            await session.abortTransaction();
                            await session.endSession();
                            resolve(connection);
                        } catch (e) {
                            S.logger.log(e);
                            S.logger.error(`Please provide mongodb connection URL, having replica set. Below connection URL should be replica URL.`);
                            S.logger.info(connectionStr);
                            if (shouldExit) process.exit(0);
                            resolve(null);
                        }
                    } else {
                        resolve(connection);
                    }
                });

                // error can come in case of authorization issue, not connectivity issue.
                connection.once('error', async (error) => {
                    if (shouldExit) {
                        S.logger.log(error);
                        process.exit(0);
                    }
                    reject(error);
                });

                connection.on('connected', () => {
                    S.logger.log(`✅ API Maker MongoDB connected of type ${connectionType}.`);
                });

                connection.on('disconnected', () => {
                    S.logger.log(`❌ API Maker database disconnected of type ${connectionType}.`);
                });

                connection.on('reconnected', () => {
                    S.logger.log(`✅ API Maker database reconnected of type ${connectionType}.`);
                });
            } catch (e) {
                reject(e);
            }
        });
    }
}

const temp = new MongooseUtils();
export default temp;
