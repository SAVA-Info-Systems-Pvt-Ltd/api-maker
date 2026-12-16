/**
 * Wording of the "Schedule" panel of the scheduler form : every duration, countdown and time of the panel is
 * written by one of these, so the hero, the lists and the tooltips say the same thing the same way.
 *
 * All of them are pure : the panel calls them once per tick and binds the result.
 */

const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

const two = (value: number) => (value < 10 ? `0${value}` : `${value}`);

/** The digits of the big countdown. `days` is 0 for anything under a day, and the panel hides it then. */
export interface ICountdownParts {
    days: number;
    hours: string;
    minutes: string;
    seconds: string;
}

export function countdownParts(millis: number): ICountdownParts {
    const total = Math.max(0, Math.ceil(millis / SECOND)); // ceil : "00:00:01" until the moment itself.
    return {
        days: Math.floor(total / 86400),
        hours: two(Math.floor((total % 86400) / 3600)),
        minutes: two(Math.floor((total % 3600) / 60)),
        seconds: two(total % 60),
    };
}

/** "in 42s", "in 4m 32s", "in 2h 05m", "in 3d 4h" : two units at most, the smaller one dropped when it is zero. */
export function relativeFromNow(millis: number): string {
    if (millis <= 0) return 'now';
    const total = Math.ceil(millis / SECOND);
    if (total < 60) return `in ${total}s`;
    if (total < 3600) return `in ${Math.floor(total / 60)}m ${two(total % 60)}s`;
    if (total < 86400) return `in ${Math.floor(total / 3600)}h ${two(Math.floor((total % 3600) / 60))}m`;
    const hours = Math.floor((total % 86400) / 3600);
    return `in ${Math.floor(total / 86400)}d${hours ? ` ${hours}h` : ''}`;
}

/** "just now", "42s ago", "5m ago", "2h ago", "3d ago". */
export function agoFromNow(millis: number): string {
    const total = Math.floor(Math.max(0, millis) / SECOND);
    if (total < 2) return 'just now';
    if (total < 60) return `${total}s ago`;
    if (total < 3600) return `${Math.floor(total / 60)}m ago`;
    if (total < 86400) return `${Math.floor(total / 3600)}h ago`;
    return `${Math.floor(total / 86400)}d ago`;
}

/** How long a run took : "8 ms", "1.24 s", "2m 05s", "1h 02m". */
export function runDuration(millis: number): string {
    if (millis === null || millis === undefined || isNaN(millis)) return '—';
    if (millis < SECOND) return `${Math.round(millis)} ms`;
    if (millis < MINUTE) return `${(millis / SECOND).toFixed(2)} s`;
    const total = Math.round(millis / SECOND);
    if (total < 3600) return `${Math.floor(total / 60)}m ${two(total % 60)}s`;
    return `${Math.floor(total / 3600)}h ${two(Math.floor((total % 3600) / 60))}m`;
}

/** Time elapsed of a run which is still going : "00:42", "12:05", "1:02:05". */
export function elapsedClock(millis: number): string {
    const total = Math.floor(Math.max(0, millis) / SECOND);
    const hours = Math.floor(total / 3600);
    const rest = `${two(Math.floor((total % 3600) / 60))}:${two(total % 60)}`;
    return hours ? `${hours}:${rest}` : rest;
}

/**
 * "every 5 minutes" when the upcoming runs are evenly spaced, nothing when they are not (a custom expression
 * like "at 9:00 and 17:30"), where no single figure would be true.
 *
 * Read from the runs themselves instead of from the cron text, so it is right for a custom expression too.
 * A step which changes by an hour is a clock change of the time zone inside a daily schedule, not a second
 * rhythm, so the usual step is the one reported.
 */
export function cadenceOf(runs: number[]): string {
    if (!runs || runs.length < 3) return '';
    const gaps: number[] = [];
    for (let i = 1; i < runs.length; i++) gaps.push(runs[i] - runs[i - 1]);

    const counts = new Map<number, number>();
    for (const gap of gaps) counts.set(gap, (counts.get(gap) || 0) + 1);
    let usual = gaps[0];
    for (const [gap, count] of counts) if (count > counts.get(usual)) usual = gap;

    const isEven = gaps.every(gap => gap === usual || (usual >= DAY && Math.abs(gap - usual) === HOUR));
    if (!isEven) return '';
    return `every ${spanInWords(usual)}`;
}

/** 300000 → "5 minutes", 5400000 → "1 h 30 min", 86400000 → "day". Written to follow the word "every". */
export function spanInWords(millis: number): string {
    const units: [number, string][] = [[DAY, 'day'], [HOUR, 'hour'], [MINUTE, 'minute'], [SECOND, 'second']];
    for (const [size, name] of units) {
        if (millis % size === 0 && millis >= size) {
            const count = millis / size;
            return count === 1 ? name : `${count} ${name}s`;
        }
    }
    // Not a whole number of anything : the two largest units, short.
    const days = Math.floor(millis / DAY);
    const hours = Math.floor((millis % DAY) / HOUR);
    const minutes = Math.floor((millis % HOUR) / MINUTE);
    const seconds = Math.floor((millis % MINUTE) / SECOND);
    const parts = [[days, 'd'], [hours, 'h'], [minutes, 'min'], [seconds, 's']].filter(part => part[0]);
    return parts.slice(0, 2).map(part => `${part[0]} ${part[1]}`).join(' ');
}

/** Clock time of an instant in a time zone ("02:35:00 PM"), or '' when the browser does not know the zone. */
export function timeInZone(at: number, timeZone: string): string {
    try {
        return new Intl.DateTimeFormat('en-US', {
            timeZone,
            hour: '2-digit',
            minute: '2-digit',
            second: '2-digit',
            hour12: true,
        }).format(new Date(at));
    } catch (e) {
        return '';
    }
}

/** Offset of a time zone at an instant, in minutes east of UTC. `null` when the browser does not know the zone. */
export function zoneOffsetMinutes(at: number, timeZone: string): number {
    try {
        const parts: { [type: string]: string } = {};
        const formatter = new Intl.DateTimeFormat('en-US', {
            timeZone,
            hour12: false,
            year: 'numeric',
            month: '2-digit',
            day: '2-digit',
            hour: '2-digit',
            minute: '2-digit',
            second: '2-digit',
        });
        for (const part of formatter.formatToParts(new Date(at))) parts[part.type] = part.value;
        const hour = parts.hour === '24' ? 0 : +parts.hour;
        const asUtc = Date.UTC(+parts.year, +parts.month - 1, +parts.day, hour, +parts.minute, +parts.second);
        return Math.round((asUtc - Math.floor(at / SECOND) * SECOND) / MINUTE);
    } catch (e) {
        return null;
    }
}

/** 330 → "UTC+05:30". */
export function offsetLabel(minutes: number): string {
    if (minutes === null || minutes === undefined) return '';
    const abs = Math.abs(minutes);
    return `UTC${minutes < 0 ? '-' : '+'}${two(Math.floor(abs / 60))}:${two(abs % 60)}`;
}
