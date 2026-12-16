// The codes of Auth by SMS with MessageBird : the hook `send_sms` of config.toml.
//
// MESSAGEBIRD_ACCESS_KEY : of your account.
// MESSAGEBIRD_ORIGINATOR : the number or the name the SMS comes from.
import { hook, needed, taken, type SmsEvent } from '../_shared/auth-hook.ts'

hook<SmsEvent>('SEND_SMS_HOOK_SECRET', async ({ sms }) => {
    await send(`+${sms.phone}`, sms.text ?? `Your code is ${sms.otp}`)
})

async function send(to: string, text: string) {
    const answer = await fetch('https://rest.messagebird.com/messages', {
        method: 'POST',
        headers: { authorization: `AccessKey ${needed('MESSAGEBIRD_ACCESS_KEY')}` },
        body: new URLSearchParams({ originator: needed('MESSAGEBIRD_ORIGINATOR'), recipients: to.slice(1), body: text, datacoding: 'auto' }),
    })
    await taken('MessageBird', answer)
}
