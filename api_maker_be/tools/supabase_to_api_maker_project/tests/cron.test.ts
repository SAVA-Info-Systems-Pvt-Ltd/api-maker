// Group cron : pg_cron writes a heartbeat row every minute. Slow (up to 75 s) : runs only with SLOW=1.
import { beforeAll, it } from 'vitest'
import { adminClient, loose } from './support/clients'
import { env } from './support/env'
import { resetFixtures } from './support/fixtures'
import { golden } from './support/golden'
import { eventually } from './support/wait'

beforeAll(async () => {
    if (env.slow) await resetFixtures()
})

it.skipIf(!env.slow)(
    'a scheduled job runs every minute',
    async () => {
        const since = new Date().toISOString()
        await eventually(
            'heartbeat row',
            async () => {
                const { data } = await loose(adminClient()).from('cron_heartbeat').select('id').gte('beat_at', since).limit(1)
                return data && data.length > 0 ? data : null
            },
            75_000,
            2_000,
        )
        golden('heartbeat', { beat: true })
    },
    90_000,
)
