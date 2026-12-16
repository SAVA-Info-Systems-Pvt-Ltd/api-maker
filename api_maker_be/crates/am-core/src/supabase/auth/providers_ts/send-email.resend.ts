// The mails of Auth with Resend : the hook `send_email` of config.toml.
//
// RESEND_API_KEY : of your account.
// MAIL_FROM : who the mails come from (`My App <hello@example.com>`).
import { type EmailEvent, hook, type Mail, needed, taken } from '../_shared/auth-hook.ts'

hook<EmailEvent>('SEND_EMAIL_HOOK_SECRET', async ({ email_data }) => {
    // The mails are ready : the templates of the project, with their code and their link.
    for (const mail of email_data.mails ?? []) await send(mail)
})

async function send({ to, subject, html }: Mail) {
    const answer = await fetch('https://api.resend.com/emails', {
        method: 'POST',
        headers: { 'content-type': 'application/json', authorization: `Bearer ${needed('RESEND_API_KEY')}` },
        body: JSON.stringify({ from: needed('MAIL_FROM'), to: [to], subject, html }),
    })
    await taken('Resend', answer)
}
