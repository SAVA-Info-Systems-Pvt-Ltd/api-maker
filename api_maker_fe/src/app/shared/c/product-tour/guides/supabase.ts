import { ITourGuide } from '../tour-types';

export const SUPABASE: ITourGuide = {
    page: 'Supabase',
    route: '/supabase/home',
    about: 'Everything of your project moved from Supabase, one tile per page.',
    items: [
        {
            at: '[data-test="sb-home-intro"]',
            title: 'Your project',
            say: 'Your apps keep their Supabase client. This is where it answers.',
        },
        {
            at: '[data-test="sb-tile-overview"]',
            title: 'Addresses and keys',
            say: 'The addresses and the keys your apps use.',
        },
        {
            at: '[data-test="sb-tile-mail"]',
            title: 'The mails and SMS of Auth',
            say: 'Mailpit while you build, your own provider when you go live.',
        },
    ],
};
