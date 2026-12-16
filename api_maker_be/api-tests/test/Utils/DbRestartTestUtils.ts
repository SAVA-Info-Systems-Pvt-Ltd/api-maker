import Docker = require('dockerode');
import * as mongodb from 'mongodb';
import { Client } from 'pg';
import S from '../../Settings';
import ST from '../../SettingsTest';
import { EInstanceType } from '../../src/app/enums/shared/EInstanceType';
import { ISecret } from '../../src/app/interfaces/shared/models/ISecret';
import { EApiPaths, ERequestMethod } from '../../src/assets/schema-types/types';

export type TRestartKind = 'mongo' | 'mysql' | 'mariadb' | 'pg';

/** The database server of a kind : a container of the sheet, which it stops and starts, removed after its tab. */
interface IRestartServer {
    image: string;
    hostPort: number;
    containerPort: number;
    instanceType: EInstanceType;
    /** What the instance has besides its connection string. */
    instanceExtra?: any;
    /** The table as the APIs name it. */
    table: string;
    env?: string[];
    cmd?: string[];
    platform?: string;
    memoryMb?: number;
}

/**
 * The world of the TIME_TAKING_DB_RESTART sheet (test/data/ts/sheets/35_TIME_TAKING_DB_RESTART.ts) : a server of its own
 * for every kind of database, with the database `inventory` and its table `cities`, and an instance of API Maker on it
 * (`restart_<kind>`, its connection string in the default secret under `dbRestart.<kind>`). The sheet stops these servers
 * and starts them again : the databases the other sheets and everything else of this machine use are not touched.
 */
class DbRestartTestUtils {
    public isLoaded: boolean = true;

    readonly containerLabel = 'am-test-db-restart';
    readonly password = 'Restart_Pass_1';
    readonly database = 'inventory';
    readonly cities = [
        { city_id: 1, city_name: 'Ahmedabad' },
        { city_id: 2, city_name: 'Surat' },
    ];

    readonly servers: { [kind in TRestartKind]: IRestartServer } = {
        mongo: {
            image: 'mongo:8.0',
            hostPort: 27151,
            containerPort: 27017,
            instanceType: EInstanceType.MONGO_DB,
            table: 'cities',
            cmd: ['mongod', '--bind_ip_all', '--wiredTigerCacheSizeGB', '0.25'],
            memoryMb: 512,
        },
        mysql: {
            image: 'mysql:8.4',
            hostPort: 3361,
            containerPort: 3306,
            instanceType: EInstanceType.MYSQL_DB,
            table: 'cities',
            env: [`MYSQL_ROOT_PASSWORD=${this.password}`],
            cmd: ['--performance-schema=OFF', '--innodb-buffer-pool-size=32M', '--skip-log-bin', '--skip-name-resolve'],
            memoryMb: 768,
        },
        mariadb: {
            image: 'mariadb:11.4',
            hostPort: 3371,
            containerPort: 3306,
            instanceType: EInstanceType.MARIA_DB,
            table: 'cities',
            env: [`MARIADB_ROOT_PASSWORD=${this.password}`],
            cmd: ['--performance-schema=OFF', '--innodb-buffer-pool-size=32M', '--skip-log-bin', '--skip-name-resolve'],
            memoryMb: 768,
        },
        pg: {
            image: 'postgres:17',
            hostPort: 5561,
            containerPort: 5432,
            instanceType: EInstanceType.POSTGRE_SQL_DB,
            table: 'public.cities',
            env: [`POSTGRES_PASSWORD=${this.password}`],
            memoryMb: 512,
        },
    };

    private originalKeysCode: string;

    /** The name of the instance of a kind. */
    instanceName(kind: TRestartKind) {
        return `restart_${kind}`;
    }

    /** The body of POST /sites/instances. */
    instanceBody(kind: TRestartKind) {
        const name = this.instanceName(kind);
        return {
            name,
            label: name,
            active: true,
            type: this.servers[kind].instanceType,
            formType: 'CONNECTION_STRING',
            connectionString: `dbRestart.${kind}`,
            maxPoolConnections: 10,
            user: ST.g.adminUser._id.toString(),
            ...(this.servers[kind].instanceExtra || {}),
        };
    }

    /** The address of the API of the table of a kind, under /api. */
    tableUrl(kind: TRestartKind) {
        return `/schema/${ST.g.adminUser.apiPath}/${this.instanceName(kind)}/${this.database}/${this.servers[kind].table}`;
    }

    private connectionString(kind: TRestartKind) {
        const port = this.servers[kind].hostPort;
        if (kind === 'mongo') return `mongodb://127.0.0.1:${port}/?directConnection=true`;
        if (kind === 'mysql') return `mysql://root:${this.password}@127.0.0.1:${port}/mysql`;
        if (kind === 'mariadb') return `mariadb://root:${this.password}@127.0.0.1:${port}/mysql`;
        return `postgresql://postgres:${this.password}@127.0.0.1:${port}`;
    }

    // ---------------------------------------------------------------------------------------------------------------
    // Set up and clean up
    // ---------------------------------------------------------------------------------------------------------------

    /** What every tab needs : what a failed run left is removed, and the default secret names every server. */
    async setUp() {
        await this.removeContainers();
        const entries: { [key: string]: string } = {};
        for (const kind of <TRestartKind[]>Object.keys(this.servers)) entries[kind] = this.connectionString(kind);
        const secret = await this.getDefaultSecret();
        this.originalKeysCode = S.ML.m.EncryptionUtilsAM.getDecryptedStringAESRandom(secret.keysCode, S.ML.m.GeneralUtils.getCommunicationSecretAM());
        const keysCode = this.originalKeysCode.replace('module.exports = Secret;', `Object.assign(Secret, { dbRestart: ${JSON.stringify(entries)} });\nmodule.exports = Secret;`);
        await this.saveDefaultSecret(secret, keysCode);
    }

    async cleanUp() {
        await this.removeContainers();
        if (!this.originalKeysCode) return;
        await this.saveDefaultSecret(await this.getDefaultSecret(), this.originalKeysCode);
        this.originalKeysCode = undefined;
    }

    /** The server of a kind with its data, ready. */
    async startFresh(kind: TRestartKind) {
        const server = this.servers[kind];
        const docker = this.docker();
        await this.pullImageIfMissing(docker, server.image);
        const container = await docker.createContainer({
            name: this.containerName(kind),
            platform: server.platform,
            Image: server.image,
            Env: server.env,
            Cmd: server.cmd,
            Labels: { [this.containerLabel]: 'true' },
            ExposedPorts: { [`${server.containerPort}/tcp`]: {} },
            HostConfig: {
                PortBindings: {
                    [`${server.containerPort}/tcp`]: [{
                        HostIp: '127.0.0.1',
                        HostPort: `${server.hostPort}`,
                    }],
                },
                Memory: server.memoryMb ? server.memoryMb * 1024 * 1024 : undefined,
            },
        });
        await container.start();
        await this.waitUntilItAnswers(kind);
        await this.fill(kind);
    }

    /** The server goes away, at once : what it had open is cut, as when its machine goes down. */
    async stop(kind: TRestartKind) {
        await this.docker().getContainer(this.containerName(kind)).stop({ t: 0 });
    }

    /** The server comes back, its data with it. */
    async start(kind: TRestartKind) {
        await this.docker().getContainer(this.containerName(kind)).start();
        await this.waitUntilItAnswers(kind);
    }

    /** The containers of the sheet, or the one of a kind, with the volumes their images made for their data. */
    async removeContainers(kind?: TRestartKind) {
        const docker = this.docker();
        const containers = await docker.listContainers({
            all: true,
            filters: { label: [this.containerLabel] },
        });
        const removed = containers.filter(info => !kind || info.Names[0].replace('/', '') === this.containerName(kind));
        await Promise.all(removed.map(info => docker.getContainer(info.Id).remove({ force: true, v: true })));
    }

    private containerName(kind: TRestartKind) {
        return `am_test_db_restart_${kind}`;
    }

    private docker(): Docker {
        return S.ML.m.DH.docker;
    }

    private async pullImageIfMissing(docker: Docker, image: string) {
        try {
            await docker.getImage(image).inspect();
        } catch (e) {
            S.logger.log(`Pull ${image} for the sheet TIME_TAKING_DB_RESTART.`);
            const pullStream = await docker.pull(image);
            await new Promise((resolve, reject) => docker.modem.followProgress(pullStream, (err: any, output: any) => (err ? reject(err) : resolve(output))));
        }
    }

    private async waitUntilItAnswers(kind: TRestartKind) {
        const until = Date.now() + 4 * 60 * 1000;
        let lastError: any;
        while (Date.now() < until) {
            try {
                await this.run(kind, null, ['select 1']);
                return;
            } catch (e) {
                lastError = e;
                await S.ML.m.GeneralUtils.sleep(500);
            }
        }
        throw new Error(`The server of ${kind} does not answer : ${lastError?.message}`);
    }

    // ---------------------------------------------------------------------------------------------------------------
    // The data
    // ---------------------------------------------------------------------------------------------------------------

    private async fill(kind: TRestartKind) {
        const value = (text: string) => `'${text.replace(/'/g, "''")}'`;
        if (kind === 'mongo') {
            await this.run(kind, null, [], async client => client.db(this.database).collection('cities').insertMany(this.cities.map(row => ({ ...row }))));
            return;
        }
        const inserts = (table: string, id: string, name: string) => this.cities.map(row => `insert into ${table} (${id}, ${name}) values (${row.city_id}, ${value(row.city_name)})`);
        if (kind === 'pg') {
            await this.run(kind, null, [`create database ${this.database}`]);
            await this.run(kind, this.database, [
                'create table cities (city_id int primary key, city_name varchar(50))',
                ...inserts('cities', 'city_id', 'city_name'),
            ]);
            return;
        }
        const table = `${this.database}.cities`;
        await this.run(kind, null, [`create database ${this.database}`]);
        await this.run(kind, null, [
            `create table ${table} (city_id int primary key, city_name varchar(50))`,
            ...inserts(table, 'city_id', 'city_name'),
        ]);
    }

    /** Runs the statements one after the other on a connection of its own : a server going down must not take the test process with it. */
    private async run(kind: TRestartKind, database: string | null, statements: string[], onMongo?: (client: mongodb.MongoClient) => Promise<any>) {
        const url = this.connectionString(kind);
        if (kind === 'mongo') {
            const client = new mongodb.MongoClient(url, { serverSelectionTimeoutMS: 2000 });
            try {
                await client.connect();
                await client.db('admin').command({ ping: 1 });
                if (onMongo) await onMongo(client);
            } finally {
                await client.close(true);
            }
            return;
        }
        if (kind === 'pg') {
            const config = require('pg-connection-string').parse(url);
            if (database) config.database = database;
            const client = new Client({
                ...config,
                connectionTimeoutMillis: 2000,
            });
            client.on('error', () => undefined);
            try {
                await client.connect();
                for (const statement of statements) await client.query(statement);
            } finally {
                await client.end().catch(() => undefined);
            }
            return;
        }
        if (kind === 'mysql' || kind === 'mariadb') {
            const connection = require('mysql2').createConnection(url.replace('mariadb://', 'mysql://'));
            connection.on('error', () => undefined);
            try {
                for (const statement of statements) await connection.promise().query(statement);
            } finally {
                connection.destroy();
            }
            return;
        }
    }

    // ---------------------------------------------------------------------------------------------------------------
    // The default secret
    // ---------------------------------------------------------------------------------------------------------------

    private async getDefaultSecret(): Promise<ISecret> {
        return await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.GET, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites/secrets/${ST.g.apiSecret._id}`, undefined, undefined, undefined, undefined, undefined, undefined, false, true);
    }

    private async saveDefaultSecret(secret: ISecret, keysCode: string) {
        await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.PUT, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites/secrets/${ST.g.apiSecret._id}`, undefined, undefined, undefined, {
            _id: secret._id,
            name: secret.name,
            user: secret.user,
            isDefault: true,
            keysCode: S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom(keysCode, S.ML.m.GeneralUtils.getCommunicationSecretAM()),
        }, undefined, undefined, false, true);
    }
}

const temp = new DbRestartTestUtils();
export default temp;
