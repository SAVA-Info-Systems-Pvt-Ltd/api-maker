import { ITourGuide } from '../tour-types';

export const PROCESS_LOGS: ITourGuide = {
    page: 'Native Process Logs',
    route: '/utility/native-process-logs',
    about: 'The output of each server, to read or download.',
    items: [
        {
            at: '[data-tour="process-logs-read"]',
            title: 'Read',
            say: 'Reads the logs of the server you chose.',
        },
    ],
};
