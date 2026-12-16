import Docker = require('dockerode');
import S from '../../Settings';
import { IBaseClass } from '../app/interfaces/shared/IBaseClass';

class DockerUtils implements IBaseClass {
    public isLoaded: boolean = true;

    async createDockerInstanceIfNotCreated() {
        if (S.ML.m.DH.docker) return;
        require('events').EventEmitter.defaultMaxListeners = 500; // to avoid memory leak error in console.

        // Docker where the system has it, as dockerode finds it : DOCKER_HOST when it is set, else the socket of the system.
        S.ML.m.DH.docker = new Docker();
    }

    public async performOperationOnContainerByName(docker: Docker, name: string, operation: 'start' | 'stop') {
        await S.ML.m.GeneralUtils.sleep(5000);
        const nameLowerCase = name.toLowerCase();
        const containers = await docker.listContainers({ all: true });
        for (const container of containers) {
            const containerName = container.Names?.[0];
            if ((containerName || '').toLowerCase() === nameLowerCase) {
                try {
                    const containerRef = docker.getContainer(container.Id);
                    if (operation === 'start') await containerRef.start();
                    else await containerRef.stop();
                } catch (e) {
                }
            }
        }
    }
}

const temp = new DockerUtils();
export default temp;
