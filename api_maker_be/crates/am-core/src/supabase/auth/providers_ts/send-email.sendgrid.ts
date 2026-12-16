// The mails of Auth with SendGrid : the hook `send_email` of config.toml.
//
// SENDGRID_API_KEY : of your account.
// MAIL_FROM : who the mails come from (`My App <hello@example.com>`).
import { type EmailEvent, hook, type Mail, needed, taken } from '../_shared/auth-hook.ts'

hook<EmailEvent>('SEND_EMAIL_HOOK_SECRET', async ({ email_data }) => {
    // The mails are ready : the templates of the project, with their code and their link.
    for (const mail of email_data.mails ?? []) await send(mail)
})

async function send({ to, subject, html }: Mail) {
    const [, name, email] = needed('MAIL_FROM').match(/^(.*?)\s*<(.+)>$/) ?? ['', '', needed('MAIL_FROM')]
    const answer = await fetch('https://api.sendgrid.com/v3/mail/send', {
        method: 'POST',
        headers: { 'content-type': 'application/json', authorization: `Bearer ${needed('SENDGRID_API_KEY')}` },
        body: JSON.stringify({
            personalizations: [{ to: [{ email: to }] }],
            from: { email, ...(name ? { name } : {}) },
            subject,
            content: [{ type: 'text/html', value: html }],
            // The links of the mails work once : they are left as they are.
            tracking_settings: { click_tracking: { enable: false } },
        }),
    })
    await taken('SendGrid', answer)
}
