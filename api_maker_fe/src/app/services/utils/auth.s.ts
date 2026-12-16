import { Injectable } from '@angular/core';
import { ELocalStorage } from '../../../../common/app/enums/ELocalStorage';
import { IBackendSettings } from '../../interfaces/shared/IBackendSettings';
import { IUserSettings } from '../../interfaces/shared/models/IUser';

@Injectable({ providedIn: 'root' })
export class AuthS {
    gSettings: IUserSettings;
    public backendSettings: IBackendSettings;

    constructor() {
        // const beSettings = this.getBackendSettingsFromLocalStorage();
        // if (beSettings) this.backendSettings = beSettings;
    }

    // setBackendSettingsToLocalStorage(backendSettings: IBackendSettings) {
    //     this.backendSettings = backendSettings;
    //     localStorage.setItem(ELocalStorage.BACKEND_SETTINGS, JSON.stringify(backendSettings));
    // }
    //
    // getBackendSettingsFromLocalStorage(): IBackendSettings {
    //     const value = localStorage.getItem(ELocalStorage.BACKEND_SETTINGS);
    //     if (value && value !== 'undefined') return JSON.parse(value);
    // }
}
