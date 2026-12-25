import { ITourSection } from '../tour-types';
import { DB_API } from './pages';

export const P9: ITourSection = {
    id: 'p9',
    title: 'Make it fast',
    sub: 'Caching, without guessing.',
    icon: 'fas fa-tachometer-alt',
    finish: 'Your slow queries have no place left to hide.',
    steps: [
        {
            id: 'caching',
            title: 'Turn on caching',
            what: 'One switch keeps the answers of an API in Redis. Saves to the table clear them for you.',
            doIt: ['Turn on the cache of one API.', 'Call it twice.', 'Compare the times.'],
            route: DB_API,
            writes: true,
            lookOnly: 'This is your own table, so the tour changes no setting on it. Watch the video to see the times.',
            videos: ['automatic-caching'],
            docs: ['v4/docs/features/automatic-caching'],
        },
        {
            id: 'speed-numbers',
            title: 'See the speed for yourself',
            what: 'A load test on a small server shows how many calls one machine can take. Three more compare it with other tools, on the same server, and one measures a real app.',
            doIt: ['Watch the load test.', 'Watch the comparison with a tool you know.'],
            videos: ['why-rust', 'api-maker-vs-supabase', 'api-maker-vs-hasura', 'api-maker-vs-directus', 'midday-on-api-maker'],
            docs: ['v4/docs/benchmarks/index'],
        },
    ],
};
