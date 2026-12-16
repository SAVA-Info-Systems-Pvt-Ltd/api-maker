// The mails of Auth with an API of your own : the hook `send_email` of config.toml.
//
// MAIL_API_URL : it is sent { "from", "to", "subject", "html" }.
// MAIL_API_KEY : sent as `Authorization: Bearer …`.
// MAIL_FROM : who the mails come from (`My App <hello@example.com>`).
import { type EmailEvent, hook, type Mail, needed, taken } from '../_shared/auth-hook.ts'

hook<EmailEvent>('SEND_EMAIL_HOOK_SECRET', async ({ email_data }) => {
    // The mails are ready : the templates of the project, with their code and their link.
    for (const mail of email_data.mails ?? []) await send(mail)
})

async function send({ to, subject, html }: Mail) {
    const answer = await fetch(needed('MAIL_API_URL'), {
        method: 'POST',
        headers: { 'content-type': 'application/json', authorization: `Bearer ${needed('MAIL_API_KEY')}` },
        body: JSON.stringify({ from: needed('MAIL_FROM'), to, subject, html }),
    })
    await taken('The mail API', answer)
}
