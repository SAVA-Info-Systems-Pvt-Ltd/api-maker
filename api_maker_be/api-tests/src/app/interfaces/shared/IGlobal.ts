import { EBackendType, ERunMode } from '../../enums/shared/EBackendType';

export interface IGlobal {
    /** Root directory of the project. */
    appRoot: string;
    runMode: ERunMode;
    isInsideSandbox: boolean; // Check this flag only when runMode is SANDBOX

    isApiMakerSandbox: boolean;
    isStoreSandbox: boolean;

    // AM_BE_HOST: string;
    // AM_BE_PORT: string;
    // ADMIN_ID: string;
    // TOKEN: string;

    /**
     * It will be AM and Store for their respective sandbox.
     */
    BE_TYPE: EBackendType;
}
