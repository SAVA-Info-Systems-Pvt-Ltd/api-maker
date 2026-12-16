// The codes of Auth by SMS with Vonage : the hook `send_sms` of config.toml.
//
// VONAGE_API_KEY, VONAGE_API_SECRET : of your account.
// VONAGE_FROM : the number or the name the SMS comes from.
import { hook, needed, taken, type SmsEvent } from '../_shared/auth-hook.ts'

hook<SmsEvent>('SEND_SMS_HOOK_SECRET', async ({ sms }) => {
    await send(`+${sms.phone}`, sms.text ?? `Your code is ${sms.otp}`)
})

async function send(to: string, text: string) {
    const answer = await fetch('https://rest.nexmo.com/sms/json', {
        method: 'POST',
        body: new URLSearchParams({
            api_key: needed('VONAGE_API_KEY'),
            api_secret: needed('VONAGE_API_SECRET'),
            from: needed('VONAGE_FROM'),
            to: to.slice(1),
            text,
            type: 'unicode',
        }),
    })
    // Vonage answers 200 in any case : each message says whether it was taken (`status` 0).
    const { messages } = JSON.parse(await taken('Vonage', answer))
    const refused = messages?.find((message: { status: string }) => message.status !== '0')
    if (!messages?.length || refused) {
        console.error('Vonage answered', messages)
        throw new Error('Vonage did not take the message')
    }
}
