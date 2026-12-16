import Redis, { Cluster, ClusterOptions, RedisOptions } from 'ioredis';
import * as _ from 'lodash';
import * as stream from 'stream';
import { EBackendType } from '../app/enums/shared/EBackendType';
import { EEnv, RedisInternal } from '../app/interfaces/shared/settings/IAMSettings';
import S from '../../Settings';
import { EInternalRedisEventType, ERedisChannel } from '../app/enums/ERedisChannel';
import { IInternalRedisEvent } from '../app/interfaces/IClusterEvent';
import { IBaseClass } from '../app/interfaces/shared/IBaseClass';
import { IUser } from '../app/interfaces/shared/models/IUser';

/**
 * // All arguments are passed directly to the redis server,
 * // so technically ioredis supports all Redis commands.
 * // The format is: redis[SOME_REDIS_COMMAND_IN_LOWERCASE](ARGUMENTS_ARE_JOINED_INTO_COMMAND_STRING)
 * // so the following statement is equivalent to the CLI: `redis> SET mykey hello EX 10`
 * redis.set("mykey", "hello", "EX", 10);
 */
// https://thisdavej.com/guides/redis-node/node/pubsub.html
// https://redis.io/commands/set
class RedisUtils implements IBaseClass {
    public isLoaded: boolean = true;

    // Prefix: external redis. For admin and dev users.
    public keyPrefix = 'AM:temp:user';

    // Prefix: internal redis for AM system.
    public keyPrefixTempInternal = 'AM:temp:internal';
    public keyPrefixAutoIncrement = 'AM:important:auto-increment';

    private defaultRedisOptions: RedisOptions = {
        autoResendUnfulfilledCommands: false,
        retryStrategy: this.getRetryStrategy,
        reconnectOnError(): boolean | 1 | 2 {
            return 1;
        },
    };

    public load() {
        this.initRedisInternalConnection();
    }

    /**
     * enableOfflineQueue will be true for internalRedis. <br/>
     * redisInternalPub publishes the FLUSH_ALL event of resetAllCacheInternalRedis.
     */
    private initRedisInternalConnection() {
        const redisInternal: RedisInternal = S.am.redisInternal;
        const redisNodes = redisInternal?.nodes || [];

        if (redisNodes?.length > 1) {
            const commonClusterOptions: ClusterOptions = {
                clusterRetryStrategy: this.getRetryStrategySilent,
                redisOptions: this.clusterRedisOptions(redisNodes),
            };
            S.ML.m.DH.redisInternal = new Redis.Cluster(redisNodes, {
                enableOfflineQueue: true,
                ...commonClusterOptions,
            }); // we need "enableOfflineQueue" true for internal redis.
            S.ML.m.DH.redisInternalPub = new Redis.Cluster(redisNodes, { ...commonClusterOptions });
        } else if (redisNodes?.length === 1) {
            const pubSubOptions: RedisOptions = { ...this.defaultRedisOptions };
            pubSubOptions.retryStrategy = this.getRetryStrategySilent;

            S.ML.m.DH.redisInternal = new Redis({
                port: redisNodes[0].port,
                host: redisNodes[0].host,
                password: redisNodes[0].pass,
                ...this.defaultRedisOptions,
            });
            S.ML.m.DH.redisInternalPub = new Redis({
                port: redisNodes[0].port,
                host: redisNodes[0].host,
                password: redisNodes[0].pass,
                ...pubSubOptions,
            }); // enableOfflineQueue is not working for this.
        } else {
            setTimeout(() => {
                process.exit(1);
            }, 100);
            throw new Error('Please provide redisInternal settings in package.json');
        }

        this.addErrorEventListener(ERedisType.redisInternal, S.ML.m.DH.redisInternal, true, true);
        this.addErrorEventListener(ERedisType.redisInternalPub, S.ML.m.DH.redisInternalPub, false, false);
    }

    /**
     * Connection options of every node of a Redis Cluster. ioredis signs in to a node with its "password" or with
     * these options, never with "pass" (the name the settings of API Maker use) : without them, a cluster that asks
     * for a password answers NOAUTH to every node and API Maker can not start. The nodes of a cluster share one
     * password (they sign in to each other with it).
     */
    public clusterRedisOptions(nodes: { pass?: string }[]): RedisOptions {
        const pass = (nodes || []).find(node => node?.pass)?.pass;
        return pass ? { password: pass } : {};
    }

    private addErrorEventListener(type: ERedisType, redis: Redis | Cluster, printLog: boolean, resetCacheOnConnect: boolean) {
        redis.on('error', (e) => {
            if (printLog) S.logger.error(`Redis connection error of type '${type}' and error is `, e);
        });
        redis.on('connect', () => {
            if (printLog) S.logger.log(`✅ Redis connected of type '${type}'.`);

            setTimeout(async () => {
                /*
                - #redisInternal
                - Like a backend process which starts, the test run starts with the caches of the server under test reset.
                */
                if (type === ERedisType.redisInternal && resetCacheOnConnect) await S.ML.m.RedisUtils.resetAllCacheInternalRedis();
            }, 1000);
        });
    }

    private getRetryStrategy(times) {
        S.logger.log(`[${new Date().toISOString()}] Redis retry attempt ${times}`);
        return 5000;
    }

    private getRetryStrategySilent(times) {
        return 5000;
    }

    // if redis is external, then it's value might not present.
    async setValue(redis: Redis | Cluster, key: string, value: string, expireInSeconds?: number) {
        if (!redis) return;
        if (expireInSeconds) await redis.set(key, value, 'EX', Math.ceil(Math.abs(expireInSeconds)));
        else await redis.set(key, value);
    }

    /**
     * externalRedis might not be available.
     * pattern = it should end with * to select multiple keys
     */
    removeKeysAsync(redis: Redis | Cluster, pattern: string): Promise<number> {
        return new Promise<number>(async (resolve, reject) => {
            if (!redis) return resolve(0);
            const nodes = await this.getRedisNodes(redis);
            try {
                let removeCount = 0;
                for (const node of nodes) {
                    // eslint-disable-next-line promise/param-names
                    await new Promise((resolveTemp, rejectTemp) => {
                        try {
                            const scanStream = node.scanStream({ match: pattern });
                            scanStream.on('data', async (resultKeys: string[]) => {
                                removeCount += resultKeys.length;
                                if (resultKeys.length) await node.del(<any>resultKeys);
                            });
                            const cleanupFun = stream.finished(<any>scanStream, (err) => {
                                if (err) S.logger.error(err);
                                resolveTemp(removeCount);
                                cleanupFun();
                            });
                        } catch (e) {
                            rejectTemp(e);
                        }
                    });
                }
                resolve(removeCount);
            } catch (e) {
                reject(e);
            }
        });
    }

    public async removeAllExternalRedisKeys(redis: Redis | Cluster, user: IUser) {
        if (!redis) return;
        S.logger.log(`[Start]: Clean external redis of admin userId: ${user._id}`);
        await Promise.all([
            this.removeKeysAsync(redis, `${this.keyPrefix}:${user._id.toString()}:*`),
        ]);
        S.logger.log(`[End]:   Clean external redis of admin userId: ${user._id}`);
    }

    public async removeAllInternalRedisKeys(redis: Redis | Cluster, user: IUser) {
        if (!redis) return;
        S.logger.log(`[Start]: Clean internal redis of admin userId: ${user._id}`);
        await Promise.all([
            this.removeKeysAsync(redis, `${this.keyPrefixTempInternal}:${user._id.toString()}:*`),
            this.removeKeysAsync(redis, `${this.keyPrefixAutoIncrement}:${user.apiPath}:*`),
        ]);
        S.logger.log(`[End]:   Clean internal redis of admin userId: ${user._id}`);
    }

    // ex: AM:important:auto-increment:admin:mongodb_ins:addin_db:auto_increment_test:counter
    public getAutoIncrementKey(apiPath: string, instanceName: string, database: string, collection: string, pathOfKeys: string[]) {
        if (!_.isEmpty(pathOfKeys)) return `${this.keyPrefixAutoIncrement}:${apiPath}:${instanceName}:${database}:${collection}:${pathOfKeys.join('.')}`;
        else return `${this.keyPrefixAutoIncrement}:${apiPath}:${instanceName}:${database}:${collection}`;
    }

    // AM:important:auto-increment:test:mongodb:inventory:customers:customer_id.isAutoIncrementByAM
    public async resetAutoIncrement(redis: Redis | Cluster, apiPath: string, instanceName: string, database: string, collection: string, pathOfKeys: string[], value: any) { // this function is used from test utils.
        if (!redis) return;
        const key = this.getAutoIncrementKey(apiPath, instanceName, database, collection, pathOfKeys);
        await this.setValue(redis, key, value);
    }

    /**
     * First remove redis cache.
     * Then publish event and tell every backend process to drop its caches.
     */
    public async resetAllCacheInternalRedis() {
        await Promise.all([
            this.removeKeysAsync(S.ML.m.DH.redisInternal, `${S.ML.m.RedisUtils.keyPrefixTempInternal}*`),
        ]);

        const internalRedisEvent = <IInternalRedisEvent>{
            beType: EBackendType.AM,
            type: EInternalRedisEventType.FLUSH_ALL,
            uniqueProcessId: S.ML.m.SEnvUtils.getEnv(EEnv.uniqueProcessId),
            workerId: S.ML.m.SEnvUtils.getEnv(EEnv.workerId),
            collectionName: <any>'*',
        };

        await S.ML.m.RedisUtils.publish(ERedisChannel.NODE_CACHE_EVENTS, internalRedisEvent);
        S.logger.log(`Reset redis cache internal temporary.`);
    }

    // Note that in a Redis Cluster, only clients that are connected to the same node as the publishing client are included in the count.
    public async publish(channel: ERedisChannel, data: any) {
        return new Promise<void>(async (resolve, reject) => {
            /**
             * Redis findings on cluster environment.
             * "subscribe c1" in diff nodes and "publish c1 hello" to any one node, we can get hello to all nodes, it returns 0 and not returning count of subscribers.
             * So we can not trust on return number.
             */
            S.ML.m.DH.redisInternalPub.publish(channel, JSON.stringify(data), (err, result) => {
                if (err) reject(err);
                else resolve();
            });
        });
    }

    /**
     * The connections a SCAN runs on, one by one : the masters of a Redis Cluster (a SCAN does not go through the
     * cluster), else the connection itself. A cluster that just connected has not read its slots yet and knows no
     * master : it is waited for, never scanned itself (it has no scanStream, which crashed API Maker at every start
     * on a Redis Cluster).
     */
    public async getRedisNodes(redis: Redis | Cluster, waitMs: number = 30_000): Promise<Redis[]> {
        if (!redis) return [];
        const cluster = <Cluster>redis;
        if (typeof cluster.nodes !== 'function') return [<Redis>redis];
        if (cluster.status !== 'ready') {
            await new Promise<void>((resolve) => {
                const timer = setTimeout(resolve, waitMs);
                cluster.once('ready', () => {
                    clearTimeout(timer);
                    resolve();
                });
            });
        }
        return cluster.nodes('master') || [];
    }
}

const temp = new RedisUtils();
export default temp;

enum ERedisType {
    redisInternal = 'redisInternal',
    redisInternalPub = 'redisInternalPub',
}
