import { ITourGuide } from '../tour-types';

export const ER_DIAGRAM: ITourGuide = {
    page: 'ER Diagram',
    route: '/diagram',
    about: 'Your tables and how they link, drawn from your schemas.',
    items: [
        {
            at: '[data-tour="er-load"]',
            title: 'Draw',
            say: 'Draws the tables ticked on the left.',
        },
    ],
};
