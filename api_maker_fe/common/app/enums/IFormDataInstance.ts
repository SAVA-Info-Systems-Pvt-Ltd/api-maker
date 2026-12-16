import { IAPIListTab } from '../interfaces/shared/pages/api-list/IAPIListTab';
import { EFormMode } from './EFormMode';
import { EventEmitter } from '@angular/core';
import { EFormAction } from './EFormAction';
import { EHookType } from './shared/EHookType';

export interface IFormDataInstance<T> {
    mode?: EFormMode;
    eventChannel?: EventEmitter<IEventData>;
    formData?: T;

    // hooks form data
    hookType?: EHookType;
    sourceArr?: any[]

}

export interface IEventData {
    action: EFormAction;
    data?: any;

    isOpen?:string;
    closeModal?: boolean;
    tab?: IAPIListTab;
    focus?: string; // part of the opened form to bring forward, ex: 'git' of the user info dialog
}
