// The settings a story needs other than the ones of the project (`export const settings = { 'auth.enable_signup': false }`) : the service
// of each side is started again with them before the story, and as it was after it.
import { execFileSync } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { dir } from './side.mjs'

/** The variable of Supabase's Auth a setting of `config.toml` is, as the command line writes it. */
const VARIABLES = {
  'auth.email.enable_confirmations': ['MAILER_AUTOCONFIRM', (on) => !on],
  'auth.sms.enable_confirmations': ['SMS_AUTOCONFIRM', (on) => !on],
  'auth.enable_signup': ['DISABLE_SIGNUP', (on) => !on],
  'auth.enable_anonymous_sign_ins': ['EXTERNAL_ANONYMOUS_USERS_ENABLED'],
  'auth.enable_manual_linking': ['SECURITY_MANUAL_LINKING_ENABLED'],
  'auth.minimum_password_length': ['PASSWORD_MIN_LENGTH'],
  'auth.email.double_confirm_changes': ['MAILER_SECURE_EMAIL_CHANGE_ENABLED'],
  'auth.email.secure_password_change': ['SECURITY_UPDATE_PASSWORD_REQUIRE_REAUTHENTICATION'],
  'auth.email.require_current_password': ['SECURITY_UPDATE_PASSWORD_REQUIRE_CURRENT_PASSWORD'],
  'auth.email.otp_length': ['MAILER_OTP_LENGTH'],
  'auth.sessions.timebox': ['SESSIONS_TIMEBOX'],
  'auth.sessions.inactivity_timeout': ['SESSIONS_INACTIVITY_TIMEOUT'],
}
for (const hook of ['send_email', 'send_sms', 'custom_access_token', 'mfa_verification_attempt', 'password_verification_attempt', 'before_user_created']) {
  for (const part of ['enabled', 'uri', 'secrets']) VARIABLES[`auth.hook.${hook}.${part}`] = [`HOOK_${hook}_${part}`.toUpperCase()]
}

const script = (name, words, env = {}) => execFileSync(fileURLToPath(new URL(name, import.meta.url)), words, { env: { ...process.env, ...env }, stdio: ['ignore', 'ignore', 'inherit'] })

/** Starts the services of some sides (`supabase`, `engine`) again with settings ; with none : as the project has them. */
export function start(sides, settings = {}) {
  for (const side of sides) {
    if (side === 'engine') {
      script('engine.sh', ['restart'], Object.fromEntries(Object.entries(settings).map(([name, value]) => [`SUPABASE_${name.toUpperCase().replaceAll('.', '_')}`, String(value)])))
      continue
    }
    const file = join(dir, 'auth.story.env')
    writeFileSync(file, Object.entries(settings).map(([name, value]) => {
      const [variable, of = (same) => same] = VARIABLES[name] ?? (() => { throw new Error(`settings.mjs does not know the variable of ${name}`) })()
      return `GOTRUE_${variable}=${of(value)}\n`
    }).join(''))
    script('supabase.sh', ['settings', file])
  }
}
