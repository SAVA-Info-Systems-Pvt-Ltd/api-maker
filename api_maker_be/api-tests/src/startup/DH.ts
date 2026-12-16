import type * as Docker from 'dockerode'; // Types only : the package is not loaded at runtime.
import * as IORedis from 'ioredis';
import { IBaseClass } from '../app/interfaces/shared/IBaseClass';
import { IGlobal } from '../app/interfaces/shared/IGlobal';
// eslint-disable-next-line no-undef
import Global = NodeJS.Global;

class DH implements IBaseClass {
    public isLoaded: boolean = true;
    global: Global & IGlobal = <any>global;

    // RedisUtils.ts
    public redisInternal: IORedis.Redis | IORedis.Cluster;
    public redisInternalPub: IORedis.Redis | IORedis.Cluster;
    public redisExternal: IORedis.Redis | IORedis.Cluster;

    // DockerUtils.ts
    public docker: Docker;
}

const temp = new DH();
export default temp;
