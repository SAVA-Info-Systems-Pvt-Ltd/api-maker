import { ESchedulerInterval } from '../../../enums/shared/ESchedulerInterval';
import { ESchedulerRunOn } from '../../../enums/shared/ESchedulerRunOn';

/**
 * Contract of the "Schedule" panel of the scheduler form : `POST /schedulers/run-info`.
 *
 * The panel answers three questions about one scheduler : when does it run next, when did it run, and how long
 * until the next run. The backend answers the first one with the same cron library which fires the scheduler,
 * so what the panel shows is what the scheduler does, and it answers for the intervals the request carries, so
 * an interval which is being edited is shown before it is saved.
 */
export interface ISchedulerRunInfoInterval {
    timeInterval: ESchedulerInterval;
    customInterval?: string;
    timeZone: string;
    active?: boolean;
}

export interface ISchedulerRunInfoRequest {
    /** `_id` of a saved scheduler : adds its state and its recent runs to the answer. Absent while one is added. */
    schedulerId?: string;
    /** The intervals as they are in the form. */
    intervals: ISchedulerRunInfoInterval[];
    /** Upcoming runs per interval. The backend clamps it (default 5). */
    count?: number;
}

/** The upcoming runs of one interval, in the order of the request. */
export interface ISchedulerIntervalRuns {
    /** The cron expression which was evaluated : the one of the interval, or the custom one. */
    cron: string;
    timeZone: string;
    /** `false` : the interval is switched off, it does not start a run. Its times are what it would do. */
    active: boolean;
    valid: boolean;
    /** Why the expression or the time zone was refused. */
    error?: string;
    /** Epoch millis of the next runs, soonest first. Empty when not valid. */
    nextRuns: number[];
}

/** One finished run of a scheduler, as the process which ran it recorded it. */
export interface ISchedulerRun {
    /** Epoch millis. */
    startedAt: number;
    durationMS: number;
    success: boolean;
    /** First line of the error of a failed run. */
    errorMessage?: string;
    /** The interval which started the run. */
    cron?: string;
    timeZone?: string;
    /** The address of the server which ran it. */
    server?: string;
    /** The id of the server which ran it. */
    serverId?: string;
    /** The name of the server which ran it. */
    serverName?: string;
    /** Request id of the run : the log of the run carries the same one. */
    requestId?: string;
    /** A scheduler which runs in every runner : the runner of the run on its server, from 0, and how many runs it started. */
    runnerIndex?: number;
    runners?: number;
    /** The moment the run was started for, in epoch millis : the same in every run of that moment, on every server. */
    firedAt?: number;
    /** A scheduler of every server : EVERY_SERVER or EVERY_RUNNER. */
    runOn?: ESchedulerRunOn;
}

/** A run which started and did not finish yet. */
export interface ISchedulerRunInProgress {
    startedAt: number;
    cron?: string;
    timeZone?: string;
    server?: string;
    serverId?: string;
    serverName?: string;
    requestId?: string;
    runnerIndex?: number;
    runners?: number;
    firedAt?: number;
    runOn?: ESchedulerRunOn;
}

export interface ISchedulerRunInfoResponse {
    /** Clock of the server, epoch millis : the countdown follows this clock, not the one of the browser. */
    serverTime: number;
    intervals: ISchedulerIntervalRuns[];

    // The fields below are only there for a saved scheduler (`schedulerId`).
    /** The scheduler is switched on. */
    isActive?: boolean;
    /** A server of the cluster holds the scheduler and fires its intervals. */
    isRunning?: boolean;
    /** The server which holds the scheduler, when one does : the first of them for a scheduler of every server. */
    runningOn?: ISchedulerServer;
    /** Where the scheduler runs, as it is saved. */
    runOn?: ESchedulerRunOn;
    /** A scheduler of every server : the servers which run it now. */
    runningOnServers?: ISchedulerServer[];
    /** Scheduler of a developer account : those are never started. */
    isDevUserItem?: boolean;
    /** Most recent first. */
    recentRuns?: ISchedulerRun[];
    inProgress?: ISchedulerRunInProgress[];
}

/** A server of the installation which runs a scheduler. */
export interface ISchedulerServer {
    /** The id of the server : the name of its machine and its port, unless the settings name one. */
    serverId: string;
    /** The name of the server (`serverName` of its settings, else the name of its machine). */
    serverName: string;
    /** Where the server is reached from the inside. */
    address: string;
}

/** Where a scheduler runs now, in the list of schedulers : its server, or the servers of a scheduler of every server. */
export interface ISchedulerRunningOn extends ISchedulerServer {
    /** A scheduler of every server : EVERY_SERVER or EVERY_RUNNER. */
    runOn?: ESchedulerRunOn;
    /** A scheduler of every server : every server which runs it now (the first one is the one above). */
    servers?: ISchedulerServer[];
}

/** `GET /schedulers/running-on` : where each scheduler runs, by the id of the scheduler. */
export type ISchedulersRunningOn = { [schedulerId: string]: ISchedulerRunningOn };
