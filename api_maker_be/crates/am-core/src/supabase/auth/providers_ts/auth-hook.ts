// A hook of Auth as an Edge Function : the engine calls it with a body it signed, as Standard Webhooks says
// (`webhook-id`, `webhook-timestamp`, `webhook-signature`). Nobody else knows the secret, so nobody else can call it.

/** What a hook is told of a person. */
export interface User {
    id: string
    email: string
    phone: string
    user_metadata: Record<string, unknown>
    app_metadata: Record<string, unknown>
}

/** `send_sms` : a code for a phone number. */
export interface SmsEvent {
    user: User
    sms: {
        /** The number, without its `+`. */
        phone: string
        otp: string
        /** The text of `[auth.sms] template` with the code in it. */
        text?: string
    }
}

/** A mail which is ready to go out. */
export interface Mail {
    to: string
    subject: string
    html: string
}

/** `send_email` : a code and a link for somebody. */
export interface EmailEvent {
    user: User
    email_data: {
        token: string
        token_hash: string
        redirect_to: string
        /** `signup`, `invite`, `magiclink`, `recovery`, `email_change`, `reauthentication`. */
        email_action_type: string
        site_url: string
        token_new: string
        token_hash_new: string
        /** The mails themselves, made from the templates of the project (`[auth.email.template.…]`) : one, or two for a
         * change of address which both addresses confirm. */
        mails?: Mail[]
    }
}

const encoder = new TextEncoder()
const bytes = (base64: string) => Uint8Array.from(atob(base64), (letter) => letter.charCodeAt(0))

/** Whether the engine signed a body : with the secret, or one of two while it is changed (`old|new`). */
async function isSigned(headers: Headers, body: string, secrets: string): Promise<boolean> {
    const [id, at] = [headers.get('webhook-id'), headers.get('webhook-timestamp')]
    if (!id || !at || Math.abs(Date.now() / 1000 - Number(at)) > 300) return false
    const signatures = (headers.get('webhook-signature') ?? '').split(/[ ,]+/).filter((part) => part !== 'v1' && part !== '')
    for (const secret of secrets.split('|')) {
        const raw = bytes(secret.trim().replace('v1,whsec_', ''))
        const key = await crypto.subtle.importKey('raw', raw, { name: 'HMAC', hash: 'SHA-256' }, false, ['verify'])
        for (const signature of signatures) {
            if (await crypto.subtle.verify('HMAC', key, bytes(signature), encoder.encode(`${id}.${at}.${body}`))) return true
        }
    }
    return false
}

/** Serves a hook : `run` does what it is for. The words of an `Error` it throws are what the person is told ; what Deno says
 * of a connection or a certificate is for the log alone. `secret` is the name of the variable which holds its secret. */
export function hook<Event>(secret: string, run: (event: Event) => Promise<void>) {
    const refused = (http_code: number, message: string) => Response.json({ error: { http_code, message } })
    Deno.serve(async (request) => {
        const secrets = Deno.env.get(secret)
        if (!secrets) return refused(500, `${secret} is not set`)
        const body = await request.text()
        if (!await isSigned(request.headers, body, secrets).catch(() => false)) return refused(401, 'Not signed by Auth')
        try {
            await run(JSON.parse(body))
            return Response.json({})
        } catch (error) {
            console.error(error)
            const own = error instanceof Error && error.constructor === Error
            return refused(502, own ? error.message : 'It could not be sent : the log of the function says why')
        }
    })
}

/** A variable the function can not do without. */
export function needed(name: string): string {
    const value = Deno.env.get(name)
    if (!value) throw new Error(`${name} is not set`)
    return value
}

/** The answer of a provider, or an error with what it said : in the log, not to the person. */
export async function taken(provider: string, answer: Response): Promise<string> {
    const said = await answer.text()
    if (!answer.ok) {
        console.error(`${provider} answered ${answer.status} : ${said}`)
        throw new Error(`${provider} did not take the message`)
    }
    return said
}
