// Written by `api-maker supabase import` : who may hear the changes of public.comments.
// Only the project's secret key, until you open it. g.req.auth.authSupabase holds the claims of the caller's token :
// its role (anon, authenticated, service_role), its user (sub), its email...
import * as T from 'types';

async function main(g: T.IAMGlobal) {
const caller = g.req.auth.authSupabase;
if (caller && caller.role === 'service_role') return { canConnect: true, errorText: '' };
return { canConnect: false, errorText: 'Only the secret key of the project hears the changes of public.comments.' };
}
module.exports = main;
