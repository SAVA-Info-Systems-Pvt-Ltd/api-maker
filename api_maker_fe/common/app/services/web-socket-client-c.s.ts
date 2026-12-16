import { Injectable } from '@angular/core';
import { NotificationCS } from './notification-c.s';
import { ELocalClientSubEventType, EWSEventType, EWSObjectType, IDeployAPIMakerProgress, IGitPullProgress, IWSNotificationResponse, IWSRegisterOnEvent, IWSResponse } from '../../assets/schema-types/types';
import { environment } from '../../../src/environments/environment';
import { AuthCS, SESSION_ENDED, SESSION_ENDED_NOTICE } from './auth-c.s';
import { IUser } from '../../../src/app/interfaces/shared/models/IUser';
import { EventCenterCS } from './event-center-c.s';
import { EGitSyncType } from '../enums/shared/git/EGitSyncType';
import { ITestRunProgress } from '../interfaces/shared/test-run/ITestRun';
import { SecureChannelCS, WS_SESSION_OVER, WsSealing } from './secure-channel-c.s';
import { gitKindFolder } from '../../../src/app/services/utils/git-folder-names';
import { localClientsOf } from './local-clients';

/**
 * Whether a message of the server says that the session of the tab was signed out : a `TOKEN_VALIDATION` whose errors
 * name it, as a text (a connection refused) or as the message of an error (a connection closed).
 */
export function isSessionEnded(message: any): boolean {
    if (message?.type !== 'TOKEN_VALIDATION' || !Array.isArray(message.errors)) return false;
    return message.errors.some((error: any) => (typeof error === 'string' ? error : error?.message) === SESSION_ENDED);
}

@Injectable({ providedIn: 'root' })
export class WebSocketClientCS {
    ws: WebSocket;
    wsClientId_BROWSER_CLIENT_SYNC_EVENTS: string;
    /** What seals and opens the messages of `ws` : the socket is inside the encrypted channel of the panel. */
    private sealing: WsSealing;

    constructor(
        public authCS: AuthCS<IUser>,
        private notificationCS: NotificationCS,
        private eventCenterCS: EventCenterCS,
        private secureChannel: SecureChannelCS,
    ) {
    }

    init() { // Just create init method so angular will create instance of it.
        this.authCS.wsClientService = this;
        this.connectToServerViaWS().then();
    }

    async connectToServerViaWS() {
        const am_authorization = this.authCS.getAccessToken();
        if (!am_authorization) {
            setTimeout(this.connectToServerViaWS.bind(this), 3000);
            return;
        }
        const adminUserPath = this.authCS.getUserPath();
        if (!adminUserPath) {
            setTimeout(this.connectToServerViaWS.bind(this), 3000);
            return;
        }

        console.log('Connecting to server...');
        const authTokenInfo = 'ws-browser-client-sync';
        const query = `authTokenInfo=${authTokenInfo}&authorization=${am_authorization}&user-path=${adminUserPath}`;

        // Inside the encrypted channel of the panel : the query (with the token) and every message are sealed.
        let sealing: WsSealing;
        try {
            const secured = await this.secureChannel.webSocket(environment.WS_HOST_PORT, query);
            sealing = secured.sealing;
            this.ws = new WebSocket(secured.url);
        } catch (e) {
            console.log(e);
            setTimeout(this.connectToServerViaWS.bind(this), 3000);
            return;
        }
        const ws = this.ws;
        ws.binaryType = 'arraybuffer';
        this.sealing = sealing;
        const registeredEvents = [];

        const sendRegisterEvent = () => {
            this.sendToServer({
                objType: EWSObjectType.REGISTER,
                onEvents: [{
                    eventType: EWSEventType.BROWSER_CLIENT_SYNC_EVENTS,
                }],
            });
        };

        this.ws.onmessage = async (event) => {
            let text: string;
            try {
                text = await sealing.open(event.data);
            } catch (e) {
                // A message which can not be opened : the ones after it can not be either. A new connection.
                console.log(e);
                ws.close();
                return;
            }
            const serverResp = JSON.parse(text);
            // The session of this tab was signed out (Active Sessions) : the panel signs out at once, rather than
            // connecting again every few seconds with a token the server refuses.
            if (isSessionEnded(serverResp)) {
                this.authCS.logout(SESSION_ENDED_NOTICE);
                return;
            }
            if (serverResp.type === EWSObjectType.CONNECTED && serverResp.response.connected) sendRegisterEvent();
            else if (serverResp.type === EWSObjectType.REGISTER) {
                if (serverResp?.response?.validOnEvents?.length) {
                    for (const validEvent of <IWSRegisterOnEvent[]>serverResp.response.validOnEvents) {
                        if (validEvent.eventType === EWSEventType.BROWSER_CLIENT_SYNC_EVENTS) this.wsClientId_BROWSER_CLIENT_SYNC_EVENTS = validEvent.wsClientId;
                        registeredEvents.push(validEvent);
                    }
                    console.log(`✅ Connected to server via WS`);
                }
            } else await this.processReceivedEvent(serverResp);
        };

        this.ws.onclose = (event) => {
            console.log('Connection closed.');
            // The session of the channel is over : the next connection starts a new one.
            if (event.code === WS_SESSION_OVER) this.secureChannel.dropSession();
            this.cleanWS();
            setTimeout(this.connectToServerViaWS.bind(this), 3000);
        };

        this.ws.onerror = () => {
            this.cleanWS();
            setTimeout(this.connectToServerViaWS.bind(this), 3000);
        };
    }

    cleanWS() {
        if (this.ws) {
            this.ws.onopen = null;
            this.ws.onmessage = null;
            this.ws.onerror = null;
            this.ws.onclose = null;
            this.ws.close();
        }
    }

    /** Sends a message to the server, sealed; the messages go in the order of the calls. */
    sendToServer(data: any) {
        const ws = this.ws;
        const sealing = this.sealing;
        if (!ws || !sealing) return;
        sealing.seal(JSON.stringify(data)).then(sealed => {
            if (ws.readyState === WebSocket.OPEN) ws.send(sealed);
        }, e => console.log(e));
    }

    async processReceivedEvent(serverResp: IWSResponse) {
        if (serverResp.type === EWSObjectType.BROWSER_DATA_REQ_RES) {
            if (serverResp.errors?.length) {
                console.error(serverResp.errors);
                return;
            }

            const response: IWSNotificationResponse = <any>serverResp.response;
            if (response.eventType === ELocalClientSubEventType.BROWSER_DATA_MODIFIED_IN_DATABASE) {
                const data: { folderChanged: any; } = response.eventData;
                this.eventCenterCS.dataChangedInDatabase.next(data.folderChanged);
            } else if (response.eventType === ELocalClientSubEventType.BROWSER_GIT_PULL_HAPPENED) {
                // A pull has just replaced every `_id` of the account, so what this tab holds is stale.
                // The one exception is the tab which started it : its Git page is showing the log
                // of the run, and reloading here would wipe that the moment it is worth reading. That
                // page reads again what the pull replaced, so it needs no reload.
                if (this.eventCenterCS.gitPullOwnedByThisTab) return;
                setTimeout(() => { // reload after 1 second.
                    window.location.reload();
                }, 1000);
            } else if (response.eventType === ELocalClientSubEventType.BROWSER_TEST_RUN_PROGRESS) {
                // Steps of a run of test cases, from the browser or from the local client. The Test Cases page owns the state.
                this.eventCenterCS.testRunProgress.next(<ITestRunProgress>response.eventData);
            } else if (response.eventType === ELocalClientSubEventType.BROWSER_GIT_PULL_PROGRESS) {
                // Milestones of a running git pull, a handful a second. Nothing is interpreted at this
                // level : the Git page owns the state machine (GitPullS).
                this.eventCenterCS.gitPullProgress.next(<IGitPullProgress>response.eventData);
            } else if (<string>response.eventType === 'BROWSER_LOCAL_CLIENTS') {
                // Who syncs the account with its sync token : told when this tab registered, then when one comes or goes.
                this.eventCenterCS.localClients.next(localClientsOf(response.eventData));
            } else if (response.eventType === ELocalClientSubEventType.BROWSER_DEPLOY_API_MAKER_PROGRESS) {
                // Every server upgrading itself reports here, several times a second while npm install
                // runs. Nothing is interpreted at this level : the deploy page owns the state machine.
                this.eventCenterCS.deployAPIMakerProgress.next(<IDeployAPIMakerProgress>response.eventData);
            }
        }
    }

    /**
     * The kind of item a file of the repository belongs to, by the folder of the kind in "src" : the folder of today
     * ("custom_apis"), or the one of a repository written before ("Custom APIs").
     */
    public getCategoryOfPath(path: string): EGitSyncType {
        path = path.replace(`/repo/src/`, '');
        const pathSegments = path.split('/');
        const categoryStr: string = pathSegments[0];
        if (!categoryStr) return;

        for (const key in EGitSyncType) {
            if (EGitSyncType[key] === categoryStr || gitKindFolder(EGitSyncType[key]) === categoryStr) return EGitSyncType[key];
        }
    }
}
