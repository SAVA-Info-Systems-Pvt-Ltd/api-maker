// Where the engine of the comparison stands on this machine : its ports, and the names of its containers. Two checkouts run at the same
// time when each has ports of its own : AM_COMPAT_PORTS is the first two digits of all of them (default : 21), and whatever is not at 21
// has them at the end of its names. engine.sh, clients.mjs and the sample (../supabase_to_api_maker_project) go by it too. The real
// Supabase has one place, 21400 to 21411.
export const PORTS = process.env.AM_COMPAT_PORTS || '21'
if (!/^([1-5]\d|6[0-4])$/.test(PORTS)) throw new Error(`AM_COMPAT_PORTS is the first two digits of the ports, 10 to 64 : ${PORTS} is not`)

/** A port of this place : `port(500)` is 21500. */
export const port = (last) => Number(`${PORTS}${last}`)
/** The name something has at this place. */
export const own = (name) => (PORTS === '21' ? name : `${name}-${PORTS}`)
/** The project of the engine, as `docker` knows it. */
export const PROJECT = own('am-compat')
/** What the ports of both sides begin with, for a regular expression : 214.. is Supabase, 215.. the engine. */
export const OF_BOTH = `(?:214|${PORTS}5)`
