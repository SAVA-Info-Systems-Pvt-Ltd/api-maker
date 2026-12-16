import { EAmSystemLogType } from '../../enums/shared/EAmSystemLogType';

/** How a kind of system log is named and drawn, in the list of the logs and above the log itself. */
export const SYSTEM_LOG_LOOK: { [type: string]: { label: string; filter: string; icon: string; file: string } } = {
    ALL: {
        label: 'All logs',
        filter: 'All',
        icon: 'fas fa-stream',
        file: 'system-log',
    },
    [EAmSystemLogType.DOCKER_IMAGE_BUILD_LOGS]: {
        label: 'Docker image build',
        filter: 'Docker builds',
        icon: 'fab fa-docker',
        file: 'docker-image-build',
    },
    [EAmSystemLogType.GIT_PULL_HISTORY]: {
        label: 'Git pull',
        filter: 'Git pulls',
        icon: 'fab fa-git-alt',
        file: 'git-pull',
    },
};

export function systemLogLook(type: string) {
    return SYSTEM_LOG_LOOK[type] || SYSTEM_LOG_LOOK.ALL;
}

/**
 * One line which says what a log ended with : the first message of a failure (a git pull keeps its errors as JSON),
 * otherwise the last line of the output.
 */
export function systemLogPreview(logStr: string, errorStr: string, success: boolean): string {
    if (!success && errorStr) {
        const message = firstMessage(errorStr);
        if (message) return message;
    }
    const lines = (logStr || errorStr || '').split('\n').map(l => l.trim()).filter(l => !!l);
    return (lines[lines.length - 1] || '').slice(0, 240);
}

function firstMessage(text: string): string {
    try {
        const walk = (value: any): string => {
            if (typeof value === 'string') return value.trim();
            if (value && typeof value === 'object') {
                for (const key of Object.keys(value)) {
                    const found = walk(value[key]);
                    if (found) return found;
                }
            }
            return '';
        };
        const found = walk(JSON.parse(text));
        if (found) return found.split('\n')[0].slice(0, 240);
    } catch (e) {
        // not JSON : the text itself
    }
    return (text.split('\n').map(l => l.trim()).find(l => !!l && l !== '{' && l !== '[') || '').slice(0, 240);
}
