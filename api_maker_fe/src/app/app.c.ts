import { Component, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { PrimeNGConfig } from 'primeng/api';
import { Subscription } from 'rxjs';
import { GitItemHistoryC } from '../../common/app/components/git-item-history/git-item-history.c';
import { AuthCS } from '../../common/app/services/auth-c.s';
import { GitHistoryDialogCS } from '../../common/app/services/git-history-dialog-c.s';
import { JqueryCS } from '../../common/app/services/jquery-c.s';
import { MonacoFrameCS } from '../../common/app/services/monaco-frame-c.s';
import { IUser } from './interfaces/shared/models/IUser';
import { EventCenterS } from './services/utils/event-center.s';
import { WebSocketClientCS } from '../../common/app/services/web-socket-client-c.s';

@Component({
    selector: 'app-root',
    templateUrl: './app.c.html',
})
export class AppC implements OnInit, OnDestroy {
    /** The history dialog of the whole panel (GitHistoryDialogCS) : the IDE of the code editors opens it. */
    @ViewChild('panelGitHistory') panelGitHistory: GitItemHistoryC;
    private subscriptions: Subscription[] = [];

    constructor(
        private primengConfig: PrimeNGConfig,
        private jqueryS: JqueryCS,
        public authCS: AuthCS<IUser>,
        private webSocketClientCS: WebSocketClientCS,
        public eventCenterS: EventCenterS,
        private monacoFrameCS: MonacoFrameCS,
        private gitHistoryDialogCS: GitHistoryDialogCS,
    ) {
    }

    ngOnInit(): void {
        this.primengConfig.ripple = true;
        // Tooltips above the product tour (coach card 1220, explain 1232) : PrimeNG's own 1100 put them behind it.
        this.primengConfig.zIndex = { ...this.primengConfig.zIndex, tooltip: 1300 };
        this.jqueryS.bindJqueryHooks();
        this.eventCenterS.addWindowResizeListener();
        this.webSocketClientCS.init();
        this.monacoFrameCS.warmUp(); // the code editors then open without asking the server for their page
        this.subscriptions.push(this.gitHistoryDialogCS.open$.subscribe(config => this.panelGitHistory?.showModal(config)));
    }

    ngOnDestroy(): void {
        this.subscriptions.forEach(subscription => subscription.unsubscribe());
    }
}
