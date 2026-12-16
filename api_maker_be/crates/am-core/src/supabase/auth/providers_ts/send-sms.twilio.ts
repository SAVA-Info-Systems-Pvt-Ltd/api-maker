// The codes of Auth by SMS with Twilio : the hook `send_sms` of config.toml.
//
// TWILIO_ACCOUNT_SID, TWILIO_AUTH_TOKEN : of your account.
// TWILIO_FROM : a messaging service (MG…) or one of your numbers (+1…).
import { hook, needed, taken, type SmsEvent } from '../_shared/auth-hook.ts'

hook<SmsEvent>('SEND_SMS_HOOK_SECRET', async ({ sms }) => {
    await send(`+${sms.phone}`, sms.text ?? `Your code is ${sms.otp}`)
})

async function send(to: string, text: string) {
    const account = needed('TWILIO_ACCOUNT_SID')
    const from = needed('TWILIO_FROM')
    const answer = await fetch(`https://api.twilio.com/2010-04-01/Accounts/${account}/Messages.json`, {
        method: 'POST',
        headers: { authorization: `Basic ${btoa(`${account}:${needed('TWILIO_AUTH_TOKEN')}`)}` },
        body: new URLSearchParams({ To: to, Body: text, [from.startsWith('MG') ? 'MessagingServiceSid' : 'From']: from }),
    })
    await taken('Twilio', answer)
}
