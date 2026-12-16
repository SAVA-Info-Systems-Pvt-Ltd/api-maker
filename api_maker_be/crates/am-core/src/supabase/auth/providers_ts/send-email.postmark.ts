// The mails of Auth with Postmark : the hook `send_email` of config.toml.
//
// POSTMARK_SERVER_TOKEN : of your server.
// MAIL_FROM : who the mails come from (`My App <hello@example.com>`).
import { type EmailEvent, hook, type Mail, needed, taken } from '../_shared/auth-hook.ts'

hook<EmailEvent>('SEND_EMAIL_HOOK_SECRET', async ({ email_data }) => {
    // The mails are ready : the templates of the project, with their code and their link.
    for (const mail of email_data.mails ?? []) await send(mail)
})

async function send({ to, subject, html }: Mail) {
    const answer = await fetch('https://api.postmarkapp.com/email', {
        method: 'POST',
        headers: { accept: 'application/json', 'content-type': 'application/json', 'x-postmark-server-token': needed('POSTMARK_SERVER_TOKEN') },
        body: JSON.stringify({ From: needed('MAIL_FROM'), To: to, Subject: subject, HtmlBody: html, MessageStream: 'outbound', TrackLinks: 'None' }),
    })
    await taken('Postmark', answer)
}
