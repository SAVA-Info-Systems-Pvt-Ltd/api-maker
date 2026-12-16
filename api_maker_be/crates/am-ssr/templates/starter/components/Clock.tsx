import { formatDate } from 'am-ssr';

/** The time of the server : rendered with a page, or alone by `/api/clock`. */
export default function Clock({ now }: { now: Date }) {
    return (
        <p class="clock">
            <span class="clock-time">{formatDate(now, 'HH:mm:ss')}</span>
            <span class="muted"> UTC on the server, {formatDate(now, 'dddd D MMMM YYYY')}</span>
        </p>
    );
}
