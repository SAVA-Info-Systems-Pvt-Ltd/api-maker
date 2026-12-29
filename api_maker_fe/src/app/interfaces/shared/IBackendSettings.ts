export interface IBackendSettings {
    extensions: boolean,
    osType: 'Linux' | 'Darwin' | 'Windows_NT';
    /** 'rust' on API Maker v4 (the server). */
    edition?: 'rust';
    /** API Maker v4 : the npm package of its releases for the machine of the server (`@sava-info-systems/api-maker-linux-x64`). */
    releasePackage?: string;
    /** The Docker image the server runs from (`savainfosystems/api-maker:4.6.0`), when it runs in one. */
    dockerImage?: string;
    /** Why the server does not update itself from the panel : it runs in a container of an image, whose version is its own. */
    selfUpdateRefusal?: string;
    /** Who changes the version then : API Maker Cloud, API Maker Launchpad, or the person who runs the container (`docker`). */
    selfUpdateBy?: 'cloud' | 'launchpad' | 'docker';
    /**
     * How the server was installed : API Maker Cloud, API Maker Launchpad, the install script of the website, the Docker image run by
     * hand, the npm package, a folder of one's own, or a build of the sources. Missing on older servers.
     */
    installedBy?: TInstalledBy;
    /**
     * The project of Supabase this server runs, when it runs one : its name, and the path of its account. That account
     * gets the Supabase section (one tile on its dashboard).
     */
    supabase?: { project: string; adminPath: string };
}

/** How a server of API Maker was installed (`installedBy` of the backend settings). */
export type TInstalledBy = 'cloud' | 'launchpad' | 'script' | 'docker' | 'npm' | 'manual' | 'source';
