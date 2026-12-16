// The codes of Auth by SMS with Textlocal : the hook `send_sms` of config.toml.
//
// TEXTLOCAL_API_KEY : of your account.
// TEXTLOCAL_SENDER : the name the SMS comes from.
import { hook, needed, taken, type SmsEvent } from '../_shared/auth-hook.ts'

hook<SmsEvent>('SEND_SMS_HOOK_SECRET', async ({ sms }) => {
    await send(`+${sms.phone}`, sms.text ?? `Your code is ${sms.otp}`)
})

async function send(to: string, text: string) {
    const answer = await fetch('https://api.textlocal.in/send/', {
        method: 'POST',
        body: new URLSearchParams({ apikey: needed('TEXTLOCAL_API_KEY'), sender: needed('TEXTLOCAL_SENDER'), numbers: to.slice(1), message: text }),
    })
    // Textlocal answers 200 in any case : `status` says whether it took the message.
    const said = JSON.parse(await taken('Textlocal', answer))
    if (said.status !== 'success') {
        console.error('Textlocal answered', said)
        throw new Error('Textlocal did not take the message')
    }
}
