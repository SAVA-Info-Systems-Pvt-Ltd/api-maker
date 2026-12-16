// The mails of Auth through an SMTP server : the hook `send_email` of config.toml.
//
// SMTP_HOST, SMTP_PORT : the server (465 : TLS from the first byte ; 587 and the others : STARTTLS when the server has it).
// SMTP_USER, SMTP_PASS : leave SMTP_USER away for a relay without a sign-in.
// MAIL_FROM : who the mails come from (`My App <hello@example.com>`).
import { type EmailEvent, hook, type Mail, needed } from '../_shared/auth-hook.ts'

hook<EmailEvent>('SEND_EMAIL_HOOK_SECRET', async ({ email_data }) => {
    // The mails are ready : the templates of the project, with their code and their link.
    for (const mail of email_data.mails ?? []) await send(mail)
})

const encoder = new TextEncoder()

/** A text as base64, in lines a mail may have. */
function base64(text: string, width = 76): string {
    let letters = ''
    for (const byte of encoder.encode(text)) letters += String.fromCharCode(byte)
    return btoa(letters).replace(new RegExp(`.{${width}}(?=.)`, 'g'), '$&\r\n')
}

/** A line of a mail server, then its answer : one which is not of the kind (2xx, 3xx) ends the mail. */
async function say(connection: Deno.Conn, line: string | undefined, kind: '2' | '3' = '2'): Promise<string> {
    if (line !== undefined) {
        const bytes = encoder.encode(`${line}\r\n`)
        for (let sent = 0; sent < bytes.length;) sent += await connection.write(bytes.subarray(sent))
    }
    let said = ''
    const read = new Uint8Array(4096)
    // The last line of an answer has a space after its code : `250 OK`, after `250-…`.
    while (!/^\d{3} .*\r?\n$/m.test(said)) {
        const count = await connection.read(read)
        if (count === null) throw new Error('The mail server went away')
        said += new TextDecoder().decode(read.subarray(0, count))
    }
    if (said[0] !== kind) {
        console.error(`The mail server answered ${said.trim()}`)
        throw new Error('The mail server did not take the mail')
    }
    return said
}

async function send({ to, subject, html }: Mail) {
    const hostname = needed('SMTP_HOST')
    const port = Number(Deno.env.get('SMTP_PORT') ?? 587)
    const [, name, from] = needed('MAIL_FROM').match(/^(.*?)\s*<(.+)>$/) ?? ['', '', needed('MAIL_FROM')]
    let secure = port === 465
    let connection: Deno.Conn = secure ? await Deno.connectTls({ hostname, port }) : await Deno.connect({ hostname, port })
    try {
        await say(connection, undefined)
        const able = await say(connection, 'EHLO api-maker')
        if (!secure && /^250[ -]STARTTLS\b/im.test(able)) {
            await say(connection, 'STARTTLS')
            connection = await Deno.startTls(connection as Deno.TcpConn, { hostname })
            secure = true
            await say(connection, 'EHLO api-maker')
        }
        const user = Deno.env.get('SMTP_USER')
        if (user) {
            // A password goes over the Internet encrypted, or not at all.
            if (!secure && !/^(localhost|127\.|\[?::1)/.test(hostname)) throw new Error('The mail server offers no encryption')
            await say(connection, `AUTH PLAIN ${base64(`\0${user}\0${needed('SMTP_PASS')}`, 9999)}`)
        }
        await say(connection, `MAIL FROM:<${from}>`)
        await say(connection, `RCPT TO:<${to}>`)
        await say(connection, 'DATA', '3')
        const mail = [
            `From: ${name ? `=?utf-8?B?${base64(name, 9999)}?= ` : ''}<${from}>`,
            `To: <${to}>`,
            `Subject: =?utf-8?B?${base64(subject, 9999)}?=`,
            `Date: ${new Date().toUTCString().replace('GMT', '+0000')}`,
            `Message-ID: <${crypto.randomUUID()}@${from.split('@')[1]}>`,
            'MIME-Version: 1.0',
            'Content-Type: text/html; charset=utf-8',
            'Content-Transfer-Encoding: base64',
            '',
            base64(html),
            '.',
        ]
        await say(connection, mail.join('\r\n'))
        await say(connection, 'QUIT').catch(() => {})
    } finally {
        connection.close()
    }
}
