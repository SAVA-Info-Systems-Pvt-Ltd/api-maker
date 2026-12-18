/**
 * The databases the sheets run against : the variables `scripts/test-all/env.sh` sets for a run of the test kit
 * (`AM_TEST_MONGODB`, `AM_TEST_MYSQL`, `AM_TEST_MARIADB`, `AM_TEST_POSTGRESQL`), else the servers of this machine on
 * their usual ports. Nothing here is a secret : the values are the ones of the databases of a machine of development.
 */
const env = (name: string, fallback: string) => (process.env[name] || '').trim() || fallback;

/** A connection string with its database (`/inventory`) in place of the one it names, its query kept. */
export function withDatabase(connectionString: string, database: string): string {
    const url = new URL(connectionString);
    url.pathname = `/${database}`;
    return url.toString();
}

/** A connection string of MySQL or MariaDB which runs several statements at once : the scripts of the sheets do. */
function multipleStatements(connectionString: string): string {
    const url = new URL(connectionString);
    url.searchParams.set('multipleStatements', 'true');
    return url.toString();
}

/**
 * A connection string of PostgreSQL without the database it names : API Maker then connects each call to the database of
 * the call (`inventory`), as the sheets expect. A database named in the string is the one of every call
 * (`AM_TEST_POSTGRESQL` of the test kit names `/postgres`).
 */
function withoutDatabase(connectionString: string): string {
    const url = new URL(connectionString);
    url.pathname = '';
    return url.toString();
}

const DATABASES = {
    mongodb: env('AM_TEST_MONGODB', 'mongodb://127.0.0.1:27017/?replicaSet=rs0&directConnection=true'),
    mysql_8: multipleStatements(env('AM_TEST_MYSQL', 'mysql://root:root@127.0.0.1:3307/mysql')),
    mariadb: multipleStatements(env('AM_TEST_MARIADB', 'mariadb://root:root@127.0.0.1:3308/mysql')),
    postgresql: withoutDatabase(env('AM_TEST_POSTGRESQL', 'postgresql://postgres:postgres@127.0.0.1:5432')),
};

export default DATABASES;
