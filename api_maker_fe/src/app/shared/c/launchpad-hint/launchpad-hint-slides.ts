import { TInstalledBy } from '../../../interfaces/shared/IBackendSettings';
import { ITourVideo, TOUR_VIDEOS } from '../product-tour/tour-videos';

/**
 * The slides of the Launchpad tour. Every fact comes from apimaker.dev (the download page, the home page, the videos
 * of Launchpad) : keep them true to the website.
 */

/** The picture on top of a slide. */
export type TSlideArt = 'launchpad' | 'local' | 'cloud' | 'day-two' | 'start';

export interface IHintSlide {
    key: TSlideArt;
    /** The small word over the title. */
    kicker: string;
    title: string;
    /** Short sentences. */
    text: string;
    /** Up to three ticks under the text. */
    points?: string[];
    /** The numbered steps of the last slide. */
    steps?: { title: string; text: string }[];
    /** A video of the website (its address under apimaker.dev/videos, its title and length). None when the list of the website lost it. */
    video?: ITourVideo;
    /** A page of the docs that says the same, step by step. */
    docs?: { title: string; url: string };
}

/** A video of the website, by its slug. */
export function videoOf(slug: string): ITourVideo | undefined {
    return TOUR_VIDEOS.find((video) => video.slug === slug);
}

/** How the server was installed, in one short sentence. */
export function installedSentence(by?: TInstalledBy | null): string {
    switch (by) {
    case 'script':
        return 'This server was installed with the install script.';
    case 'docker':
        return 'This server runs the Docker image, started by hand.';
    case 'npm':
        return 'This server runs from the npm package.';
    case 'manual':
        return 'This server was installed by hand.';
    default:
        return '';
    }
}

/** The slides, the first one saying how this server was installed. */
export function slidesFor(by?: TInstalledBy | null): IHintSlide[] {
    const installed = installedSentence(by);
    return [
        {
            key: 'launchpad',
            kicker: 'A tip for this server',
            title: 'Let Launchpad run API Maker for you',
            text: `${installed ? installed + ' ' : ''}API Maker Launchpad is a free desktop app. It installs API Maker and everything around it. Then it keeps it running. No command to type.`,
            points: ['macOS, Windows and Linux', 'On your computer and on your own servers', 'Free on your computer'],
        },
        {
            key: 'local',
            kicker: 'On your computer',
            title: 'Pick a folder and press Start',
            text: 'Launchpad starts API Maker with its MongoDB and Redis in Docker. Add any of the 8 database engines in a few clicks.',
            points: ['Every project runs on its own ports', 'An API Maker instance in one click', 'No license key to request'],
            video: videoOf('launchpad-local-mode'),
        },
        {
            key: 'cloud',
            kicker: 'On your own servers',
            title: 'Draw it, and Launchpad installs it',
            text: 'Draw your architecture. Launchpad installs it on your Ubuntu servers over SSH. One server, or a load-balanced cluster.',
            points: ['Single or clustered databases', 'Every change reviewed server by server', 'Rolling updates'],
            video: videoOf('launchpad-cloud-mode'),
        },
        {
            key: 'day-two',
            kicker: 'Day two',
            title: 'Upgrades, health and logs in one place',
            text: 'Upgrades say what they will do. See the health of every server. Open a terminal, files and logs without SSH by hand.',
            points: ['Move data between servers while it runs', 'Every byte is checked', 'Data from your laptop to production in one file'],
            video: videoOf('launchpad-day-two'),
        },
        {
            key: 'start',
            kicker: 'Put it on your server',
            title: 'Your server, ready in 4 steps',
            text: 'Launchpad installs API Maker over SSH, from your computer.',
            steps: [
                {
                    title: 'Get Launchpad',
                    text: 'Open it, then press Cloud.',
                },
                {
                    title: 'Add your server',
                    text: 'Ubuntu, from any provider.',
                },
                {
                    title: 'Choose a layout',
                    text: 'All in one, or a cluster.',
                },
                {
                    title: 'Review and deploy',
                    text: 'Nothing changes before Deploy.',
                },
            ],
            docs: {
                title: 'Put API Maker on a server',
                url: 'https://docs.apimaker.dev/v4/docs/getting-started/install-on-server.html',
            },
        },
    ];
}

/** The length of a video, as the product tour says it : `9:33`. */
export function lengthOfVideo(seconds: number): string {
    return `${Math.floor(seconds / 60)}:${String(Math.round(seconds % 60)).padStart(2, '0')}`;
}
