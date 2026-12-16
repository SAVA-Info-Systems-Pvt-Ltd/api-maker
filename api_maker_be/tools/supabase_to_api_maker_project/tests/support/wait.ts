export const sleep = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms))

/** Asks until the answer is there (not null, not undefined), or fails after the time given. */
export async function eventually<T>(
    what: string,
    ask: () => Promise<T | null | undefined>,
    timeoutMs = 10_000,
    everyMs = 250,
): Promise<T> {
    const deadline = Date.now() + timeoutMs
    for (;;) {
        const answer = await ask()
        if (answer !== null && answer !== undefined) return answer
        if (Date.now() > deadline) throw new Error(`${what} : nothing after ${timeoutMs} ms`)
        await sleep(everyMs)
    }
}

/** Waits until the list holds at least `count` items. */
export function received<T>(what: string, list: T[], count = 1, timeoutMs = 10_000): Promise<T[]> {
    return eventually(what, async () => (list.length >= count ? list : null), timeoutMs, 100)
}
