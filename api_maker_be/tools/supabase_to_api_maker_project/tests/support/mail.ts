// The emails Auth sends, read from the mail catcher's web API (Mailpit's API : Supabase's local mail, and API Maker's
// mail catcher, which answers the same API).
import { adminClient, loose } from './clients'
import { env } from './env'
import { eventually, sleep } from './wait'

export interface Mail {
    subject: string
    to: string[]
    html: string
    text: string
}

interface MailpitAddress {
    Address: string
}

/** Removes every email. Called before each action that sends one. */
export async function clearMail(): Promise<void> {
    const response = await fetch(`${env.mailUrl}/api/v1/messages`, { method: 'DELETE' })
    if (!response.ok) throw new Error(`The mail catcher did not empty its box : ${response.status}`)
}

/** The newest email to an address, waited for. */
export async function mailTo(address: string, timeoutMs = 15_000): Promise<Mail> {
    const deadline = Date.now() + timeoutMs
    const query = encodeURIComponent(`to:"${address}"`)
    while (Date.now() < deadline) {
        const found = await fetch(`${env.mailUrl}/api/v1/search?query=${query}`)
        if (found.ok) {
            const list = (await found.json()) as { messages?: { ID: string }[] }
            const newest = list.messages?.[0]
            if (newest) {
                const message = (await (await fetch(`${env.mailUrl}/api/v1/message/${newest.ID}`)).json()) as {
                    Subject: string
                    To?: MailpitAddress[]
                    HTML?: string
                    Text?: string
                }
                return {
                    subject: message.Subject,
                    to: (message.To ?? []).map((to) => to.Address),
                    html: message.HTML ?? '',
                    text: message.Text ?? '',
                }
            }
        }
        await sleep(250)
    }
    throw new Error(`No email to ${address} within ${timeoutMs} ms`)
}

/** The six-digit code of an email (the templates put it in <strong>). */
export function codeOf(mail: Mail): string {
    const found = /<strong>\s*(\d{6})\s*<\/strong>/.exec(mail.html) ?? /\b(\d{6})\b/.exec(mail.text)
    if (!found) throw new Error(`No code in the email "${mail.subject}"`)
    return found[1]
}

/** The code of the newest SMS to a number, waited for : the hook send_sms keeps it in `sms_outbox`. */
export async function smsCodeTo(phone: string): Promise<string> {
    const digits = phone.replace('+', '')
    return eventually('an SMS', async () => {
        const { data } = await loose(adminClient()).from('sms_outbox').select('code').eq('phone', digits).order('id', { ascending: false }).limit(1)
        return data?.[0]?.code as string | undefined
    })
}
