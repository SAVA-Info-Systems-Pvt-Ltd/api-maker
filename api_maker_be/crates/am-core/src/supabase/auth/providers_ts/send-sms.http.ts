// The codes of Auth by SMS with an API of your own : the hook `send_sms` of config.toml.
//
// SMS_API_URL : it is sent { "to": "+15550001111", "text": "Your code is 123456" }.
// SMS_API_KEY : sent as `Authorization: Bearer …`.
import { hook, needed, taken, type SmsEvent } from '../_shared/auth-hook.ts'

hook<SmsEvent>('SEND_SMS_HOOK_SECRET', async ({ sms }) => {
    await send(`+${sms.phone}`, sms.text ?? `Your code is ${sms.otp}`)
})

async function send(to: string, text: string) {
    const answer = await fetch(needed('SMS_API_URL'), {
        method: 'POST',
        headers: { 'content-type': 'application/json', authorization: `Bearer ${needed('SMS_API_KEY')}` },
        body: JSON.stringify({ to, text }),
    })
    await taken('The SMS API', answer)
}
