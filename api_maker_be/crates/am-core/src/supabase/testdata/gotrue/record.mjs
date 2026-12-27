// Records what Supabase Auth (GoTrue) answers, and what it sends to the hooks of a project, into `flows.json` :
// `auth/flows_tests.rs` asks the engine the same and compares.
//
//   node record.mjs <docker network of the database> <its URL as supabase_auth_admin> <its URL as postgres> [name of a scenario]
//
// With a name, that scenario alone is recorded again (or added) ; the others stay as they were recorded.
//
// The database is Supabase's (`public.ecr.aws/supabase/postgres`), its URLs the ones of that network. For each scenario a GoTrue is started with its settings (`env`), asked the steps one after the other, and removed. A step may
// hold `{{name}}` : `{{u}}` is seven digits of this run, the others were taken from an earlier step (`take`). Its body goes as JSON, or as a form
// (`form`) ; `headers` come besides. What is
// new at every run (ids, times, codes, tokens) is written as its kind (`<uuid>`, `<time>`, `<code>`…).

import { execFileSync } from 'node:child_process'
import { createHash, createHmac, generateKeyPairSync } from 'node:crypto'
import { createServer } from 'node:http'
import { readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const [, , network, database, owner, only] = process.argv
const image = 'public.ecr.aws/supabase/gotrue:v2.200.0'
const postgres = 'public.ecr.aws/supabase/postgres:17.12.0.006'
const PORT = 54188
const HOOKS = 54189
const JWT_SECRET = 'super-secret-jwt-token-with-at-least-32-characters-long'
const HOOK_SECRET = `v1,whsec_${Buffer.from('sample-hook-secret-not-real-0123').toString('base64')}`
const PASSWORD = 'Sample-Passw0rd!'
const PAGE = 'http://localhost:3000/welcome'
const JSON_TYPE = { 'content-type': 'application/json' }

// What every scenario starts from : codes are asked for, two codes for a change of email, no wait between two sendings.
const ENV = {
  API_EXTERNAL_URL: `http://127.0.0.1:${PORT}`, GOTRUE_API_HOST: '0.0.0.0', GOTRUE_API_PORT: '9999',
  GOTRUE_DB_DRIVER: 'postgres', GOTRUE_DB_DATABASE_URL: database, GOTRUE_SITE_URL: 'http://localhost:3000',
  GOTRUE_DISABLE_SIGNUP: 'false', GOTRUE_JWT_ADMIN_ROLES: 'service_role', GOTRUE_JWT_AUD: 'authenticated',
  GOTRUE_JWT_DEFAULT_GROUP_NAME: 'authenticated', GOTRUE_JWT_EXP: '3600', GOTRUE_JWT_SECRET: JWT_SECRET, GOTRUE_JWT_ISSUER: `http://127.0.0.1:${PORT}`,
  GOTRUE_EXTERNAL_EMAIL_ENABLED: 'true', GOTRUE_MAILER_AUTOCONFIRM: 'false', GOTRUE_MAILER_SECURE_EMAIL_CHANGE_ENABLED: 'true',
  GOTRUE_MAILER_OTP_LENGTH: '6', GOTRUE_SMTP_MAX_FREQUENCY: '1ns', GOTRUE_RATE_LIMIT_EMAIL_SENT: '10000',
  GOTRUE_EXTERNAL_PHONE_ENABLED: 'true', GOTRUE_SMS_AUTOCONFIRM: 'false', GOTRUE_SMS_MAX_FREQUENCY: '1ns', GOTRUE_SMS_OTP_LENGTH: '6',
  GOTRUE_RATE_LIMIT_SMS_SENT: '10000', GOTRUE_RATE_LIMIT_OTP: '10000', GOTRUE_RATE_LIMIT_VERIFY: '10000', GOTRUE_RATE_LIMIT_HEADER: 'X-Nothing',
  GOTRUE_MFA_ENABLED: 'true', GOTRUE_MFA_TOTP_ENROLL_ENABLED: 'true', GOTRUE_MFA_TOTP_VERIFY_ENABLED: 'true', GOTRUE_LOG_LEVEL: 'error',
}
const CONFIG = `[auth]
site_url = "http://localhost:3000"

[auth.email]
enable_confirmations = true
double_confirm_changes = true
max_frequency = "0s"

[auth.sms]
enable_signup = true
enable_confirmations = true
max_frequency = "0s"
`
/** A hook over HTTP : GoTrue's settings, and the project's. */
const overHttp = (name, gotrue = name) => hook(name, gotrue, 'http://{{hooks}}/' + name, HOOK_SECRET)
/** A hook which is a function of the database. */
const inDatabase = (name, fn, gotrue = name) => hook(name, gotrue, `pg-functions://postgres/flows/${fn}`)
function hook(name, gotrue, uri, secret) {
  const key = `GOTRUE_HOOK_${gotrue.toUpperCase()}`
  return {
    env: { [`${key}_ENABLED`]: 'true', [`${key}_URI`]: uri, ...(secret ? { [`${key}_SECRETS`]: secret } : {}) },
    config: `\n[auth.hook.${name}]\nenabled = true\nuri = "${uri}"\n${secret ? `secrets = "${secret}"\n` : ''}`,
  }
}
const scenario = (name, hooks, steps, env = {}, config = CONFIG) => ({
  name,
  env: Object.assign({}, ENV, ...hooks.map((one) => one.env), env),
  config: config + hooks.map((one) => one.config).join(''),
  steps,
})
const post = (name, path, body, more = {}) => ({ name, method: 'POST', path, body, ...more })
const get = (name, path, more = {}) => ({ name, method: 'GET', path, ...more })
const put = (name, body, as, more = {}) => ({ name, method: 'PUT', path: '/user', body, as, ...more })
const MAIL = { take: { code: 'send_email.email_data.token' } }
const SMS = { take: { code: 'send_sms.sms.otp' } }
const session = (name) => ({ take: { [name]: 'body.access_token' } })

const codes = scenario('each code and its way', [overHttp('send_email'), overHttp('send_sms')], [
  post('sign up', `/signup?redirect_to=${encodeURIComponent(PAGE)}`, { email: 'ann{{u}}@example.com', password: PASSWORD, data: { username: 'ann' } }, MAIL),
  post('sign up again before the code', '/signup', { email: 'ann{{u}}@example.com', password: PASSWORD }, MAIL),
  post('the code again', '/resend', { type: 'signup', email: 'ann{{u}}@example.com' }, MAIL),
  post('a wrong code', '/verify', { type: 'signup', email: 'ann{{u}}@example.com', token: 'wrong' }),
  post('the code', '/verify', { type: 'signup', email: 'ann{{u}}@example.com', token: '{{code}}' }, session('ann')),
  post('the same code again', '/verify', { type: 'signup', email: 'ann{{u}}@example.com', token: '{{code}}' }),
  post('sign up with an email which is taken', '/signup', { email: 'ann{{u}}@example.com', password: PASSWORD, data: { a: 1 } }),
  post('the code of somebody confirmed', '/resend', { type: 'signup', email: 'ann{{u}}@example.com' }),
  post('a magic link', '/otp', { email: 'ann{{u}}@example.com', create_user: false }, MAIL),
  post('the code of a magic link', '/verify', { type: 'email', email: 'ann{{u}}@example.com', token: '{{code}}' }),
  post('a magic link for nobody', '/otp', { email: 'nobody{{u}}@example.com', create_user: false }),
  post('a password is forgotten', '/recover', { email: 'ann{{u}}@example.com' }, MAIL),
  post('the code of a forgotten password', '/verify', { type: 'recovery', email: 'ann{{u}}@example.com', token: '{{code}}' }),
  post('a password of nobody is forgotten', '/recover', { email: 'nobody{{u}}@example.com' }),
  get('who is it', '/reauthenticate', { as: 'ann' }),
  post('an invitation', '/invite', { email: 'inv{{u}}@example.com', data: { team: 'x' } }, { as: 'service', ...MAIL }),
  post('the code of an invitation', '/verify', { type: 'invite', email: 'inv{{u}}@example.com', token: '{{code}}' }),
  post('a code for somebody new', '/otp', { email: 'otp{{u}}@example.com', data: { a: 1 } }, MAIL),
  post('the code of somebody new', '/verify', { type: 'email', email: 'otp{{u}}@example.com', token: '{{code}}' }),
  post('sign up by phone', '/signup', { phone: '1555{{u}}', password: PASSWORD, data: { username: 'pat' } }, SMS),
  post('the SMS again', '/resend', { type: 'sms', phone: '1555{{u}}' }, SMS),
  post('the code of the SMS', '/verify', { type: 'sms', phone: '1555{{u}}', token: '{{code}}' }, session('pat')),
  post('the SMS of somebody confirmed', '/resend', { type: 'sms', phone: '1555{{u}}' }),
  post('a code by phone', '/otp', { phone: '+1555{{u}}' }, SMS),
  post('the code by phone', '/verify', { type: 'sms', phone: '+1555{{u}}', token: '{{code}}' }),
  post('a code by phone for somebody new', '/otp', { phone: '1666{{u}}' }, SMS),
  post('a code by phone for nobody', '/otp', { phone: '1667{{u}}', create_user: false }),
  post('a phone which is none', '/otp', { phone: '12' }),
  get('who is it, by phone', '/reauthenticate', { as: 'pat' }),
  post('sign up with a phone which is taken', '/signup', { phone: '1555{{u}}', password: PASSWORD }),
])

const changes = scenario('changes of an address', [overHttp('send_email'), overHttp('send_sms')], [
  post('sign up', '/signup', { email: 'chg{{u}}@example.com', password: PASSWORD }, MAIL),
  post('the code', '/verify', { type: 'signup', email: 'chg{{u}}@example.com', token: '{{code}}' }, session('ann')),
  put('another address', { email: 'next{{u}}@example.com' }, 'ann', { take: { current: 'send_email.email_data.token', next: 'send_email.email_data.token_new' } }),
  post('a wrong code', '/verify', { type: 'email_change', email: 'next{{u}}@example.com', token: 'wrong' }),
  post('the code of the current address', '/verify', { type: 'email_change', email: 'chg{{u}}@example.com', token: '{{current}}' }),
  post('the same code again', '/verify', { type: 'email_change', email: 'chg{{u}}@example.com', token: '{{current}}' }),
  get('between the two codes', '/user', { as: 'ann' }),
  post('the code of the new address', '/verify', { type: 'email_change', email: 'next{{u}}@example.com', token: '{{next}}' }),
  get('after the two codes', '/user', { as: 'ann' }),
  put('a third address', { email: 'third{{u}}@example.com' }, 'ann', { take: { next: 'send_email.email_data.token_hash', current: 'send_email.email_data.token_hash_new' } }),
  get('the link of the new address', `/verify?token={{next}}&type=email_change&redirect_to=${PAGE}`, { as: 'nobody' }),
  get('the link of the current address', `/verify?token={{current}}&type=email_change&redirect_to=${PAGE}`, { as: 'nobody' }),
  get('a link which was used', `/verify?token={{current}}&type=email_change&redirect_to=${PAGE}`, { as: 'nobody' }),
  post('again, when nothing changes', '/resend', { type: 'email_change', email: 'third{{u}}@example.com' }),
  put('a fourth address', { email: 'four{{u}}@example.com' }, 'ann'),
  post('again by the new address', '/resend', { type: 'email_change', email: 'four{{u}}@example.com' }),
  post('again by the current address', '/resend', { type: 'email_change', email: 'third{{u}}@example.com' }, { take: { next: 'send_email.email_data.token_hash', current: 'send_email.email_data.token_hash_new' } }),
  post('the hash of the new address', '/verify', { type: 'email_change', token_hash: '{{next}}' }),
  post('the hash of the current address', '/verify', { type: 'email_change', token_hash: '{{current}}' }),
  ...['current', 'new'].map((which) => post(`a link of a change for the ${which} address`, '/admin/generate_link', { type: `email_change_${which}`, email: 'four{{u}}@example.com', new_email: 'five{{u}}@example.com' }, { as: 'service', take: { [which]: 'body.email_otp' } })),
  post('the code of its current address', '/verify', { type: 'email_change', email: 'four{{u}}@example.com', token: '{{current}}' }),
  post('the code of its new address', '/verify', { type: 'email_change', email: 'five{{u}}@example.com', token: '{{new}}' }),
  post('a link of a change to an address which is taken', '/admin/generate_link', { type: 'email_change_new', email: 'five{{u}}@example.com', new_email: 'five{{u}}@example.com' }, { as: 'service' }),
  post('a link of no known kind', '/admin/generate_link', { type: 'nothing', email: 'five{{u}}@example.com' }, { as: 'service' }),
  put('an address which is none', { email: 'nowhere' }, 'ann'),
  post('sign up by phone', '/signup', { phone: '1555{{u}}', password: PASSWORD }, SMS),
  post('the code of the SMS', '/verify', { type: 'sms', phone: '1555{{u}}', token: '{{code}}' }, session('pat')),
  put('another phone', { phone: '1556{{u}}' }, 'pat', SMS),
  post('again by the new phone', '/resend', { type: 'phone_change', phone: '1556{{u}}' }),
  post('again by the current phone', '/resend', { type: 'phone_change', phone: '1555{{u}}' }, SMS),
  post('the code with the current phone', '/verify', { type: 'phone_change', phone: '1555{{u}}', token: '{{code}}' }),
  post('the code with the new phone', '/verify', { type: 'phone_change', phone: '1556{{u}}', token: '{{code}}' }),
  get('with the new phone', '/user', { as: 'pat' }),
  post('again, when no phone changes', '/resend', { type: 'phone_change', phone: '1556{{u}}' }),
  put('a phone for somebody with an email', { phone: '1557{{u}}' }, 'ann', SMS),
  post('the code of the added phone', '/verify', { type: 'phone_change', phone: '1557{{u}}', token: '{{code}}' }),
  put('a phone which is none', { phone: 'abc' }, 'pat'),
  put('a phone which is taken', { phone: '1556{{u}}' }, 'ann'),
])

const one = scenario('one confirmation, and a wait between two', [overHttp('send_email'), overHttp('send_sms')], [
  post('sign up by phone', '/signup', { phone: '1555{{u}}', password: PASSWORD }, session('pat')),
  post('a code by phone', '/otp', { phone: '1555{{u}}' }),
  post('a code by phone too soon', '/otp', { phone: '1555{{u}}' }),
  put('another phone', { phone: '1558{{u}}' }, 'pat'),
  post('a number of the settings', '/otp', { phone: '15550001111' }),
  post('a number of the settings at once again', '/otp', { phone: '15550001111' }),
  post('the code of the settings', '/verify', { type: 'sms', phone: '15550001111', token: '123456' }),
  post('sign up', '/signup', { email: 'one{{u}}@example.com', password: PASSWORD }, MAIL),
  post('sign up too soon', '/signup', { email: 'one{{u}}@example.com', password: PASSWORD }),
  post('the code', '/verify', { type: 'signup', email: 'one{{u}}@example.com', token: '{{code}}' }, session('ann')),
  put('another address', { email: 'two{{u}}@example.com' }, 'ann', MAIL),
  put('another address too soon', { email: 'three{{u}}@example.com' }, 'ann'),
  post('the one code of the change', '/verify', { type: 'email_change', email: 'two{{u}}@example.com', token: '{{code}}' }),
  get('who is it', '/reauthenticate', { as: 'ann' }),
  get('who is it, too soon', '/reauthenticate', { as: 'ann' }),
  post('a password is forgotten', '/recover', { email: 'two{{u}}@example.com' }),
  post('a password is forgotten too soon', '/recover', { email: 'two{{u}}@example.com' }),
], {
  GOTRUE_MAILER_SECURE_EMAIL_CHANGE_ENABLED: 'false', GOTRUE_SMTP_MAX_FREQUENCY: '60s', GOTRUE_SMS_AUTOCONFIRM: 'true',
  GOTRUE_SMS_MAX_FREQUENCY: '60s', GOTRUE_SMS_TEST_OTP: '15550001111:123456',
}, CONFIG.replace('double_confirm_changes = true\nmax_frequency = "0s"', 'double_confirm_changes = false\nmax_frequency = "60s"')
  .replace('enable_confirmations = true\nmax_frequency = "0s"', 'enable_confirmations = false\nmax_frequency = "60s"') + '\n[auth.sms.test_otp]\n15550001111 = "123456"\n')

const answer = (body, status = 200, headers = JSON_TYPE) => ({ status, headers, body })
const said = {
  'an error with its code': answer('{"error":{"http_code":422,"message":"This number is blocked"}}'),
  'an error without a code': answer('{"error":{"message":"No code here"}}'),
  'an error which says nothing': answer('{"error":{"http_code":400,"message":""}}'),
  'a status of 400': answer('{"error":{"http_code":400,"message":"Bad number"}}', 400),
  'a status of 500': answer('{"error":{"http_code":500,"message":"boom"}}', 500),
  'a status of 401': answer('{}', 401),
  'a status of 403': answer('{}', 403),
  'a status of 404': answer('{}', 404),
  'a status of 429': answer('{}', 429),
  'a status of 429 which asks to come again': answer('{}', 429, { ...JSON_TYPE, 'retry-after': 'true' }),
  'a status of 503': answer('{}', 503),
  'a status of 503 which asks to come again': answer('{}', 503, { ...JSON_TYPE, 'retry-after': 'true' }),
  'a status of 202': answer('{}', 202),
  'a status of 201': answer('{}', 201),
  'a status of 204': answer('', 204, {}),
  'no body': answer(''),
  'no content type': answer('{}', 200, {}),
  'a text': answer('ok', 200, { 'content-type': 'text/plain' }),
  'a charset': answer('{}', 200, { 'content-type': 'application/json; charset=utf-8' }),
  'what is no JSON': answer('{nope'),
  'another address': answer('', 302, { location: 'http://127.0.0.1:1/' }),
}
const answers = scenario('what a hook may answer', [overHttp('send_email'), overHttp('send_sms')], [
  ...Object.entries(said).map(([name, said]) => post(`an SMS : ${name}`, '/otp', { phone: '1888{{u}}' }, { hooks: { send_sms: said } })),
  post('a mail : an error with its code', '/signup', { email: 'bad{{u}}@example.com', password: PASSWORD }, { hooks: { send_email: said['an error with its code'] } }),
  post('a mail : a status of 500', '/signup', { email: 'bad{{u}}@example.com', password: PASSWORD }, { hooks: { send_email: said['a status of 500'] } }),
  post('the same person, once the mail goes out', '/signup', { email: 'bad{{u}}@example.com', password: PASSWORD }),
  post('an SMS : too slow', '/otp', { phone: '1889{{u}}' }, { hooks: { send_sms: { ...answer('{}'), delay: 6000 } } }),
  post('an SMS : cut off', '/otp', { phone: '1890{{u}}' }, { hooks: { send_sms: { ...answer('{}'), cut: true } } }),
])

const DECIDES = ['custom_access_token', 'before_user_created', 'after_user_created', 'password_verification_attempt', 'mfa_verification_attempt']
// The hook of the claims gives them back with one more.
const ADD = { custom_access_token: 'add' }
const MEMBERS = { before_user_created: answer('{"error":{"http_code":403,"message":"Only people of example.com"}}') }
const signIn = (name, password, hooks, more = {}) => post(name, '/token?grant_type=password', { email: 'hk{{u}}@example.com', password }, { hooks, ...more })
const refresh = (name, hooks, more = {}) => post(name, '/token?grant_type=refresh_token', { refresh_token: '{{refresh}}' }, { hooks, ...more })
const decisions = scenario('the hooks which decide', [overHttp('send_email'), overHttp('send_sms'), ...DECIDES.map((name) => overHttp(name))], [
  post('sign up', '/signup', { email: 'hk{{u}}@example.com', password: PASSWORD, data: { a: 1 } }, MAIL),
  post('the code', '/verify', { type: 'signup', email: 'hk{{u}}@example.com', token: '{{code}}' }, { hooks: ADD }),
  signIn('a token without claims', PASSWORD, {}),
  signIn('claims of the project', PASSWORD, ADD, { take: { hk: 'body.access_token', refresh: 'body.refresh_token' } }),
  refresh('a new token while the hook fails', { custom_access_token: answer('{}', 500) }),
  refresh('a new token once it answers', ADD, { take: { hk: 'body.access_token', refresh: 'body.refresh_token' } }),
  signIn('a wrong password', 'nope', {}),
  signIn('a wrong password which is refused', 'nope', { password_verification_attempt: answer('{"decision":"reject","message":"Too many tries"}') }),
  get('the session goes on', '/user', { as: 'hk' }),
  signIn('the right password which is refused', PASSWORD, { password_verification_attempt: answer('{"decision":"reject","should_logout_user":true}') }),
  get('the session ended', '/user', { as: 'hk' }),
  signIn('a new session', PASSWORD, { ...ADD, password_verification_attempt: answer('{"decision":"continue"}') }, session('hk')),
  post('a second factor', '/factors', { factor_type: 'totp', friendly_name: 'phone' }, { as: 'hk', take: { factor: 'body.id', secret: 'body.totp.secret' } }),
  post('a challenge', '/factors/{{factor}}/challenge', {}, { as: 'hk', take: { challenge: 'body.id' } }),
  post('a wrong code of it', '/factors/{{factor}}/verify', { challenge_id: '{{challenge}}', code: '000000' }, { as: 'hk' }),
  post('another challenge', '/factors/{{factor}}/challenge', {}, { as: 'hk', take: { challenge: 'body.id' } }),
  post('the right code of it', '/factors/{{factor}}/verify', { challenge_id: '{{challenge}}', code: '{{totp}}' }, { as: 'hk', hooks: ADD, ...session('hk') }),
  post('a third challenge', '/factors/{{factor}}/challenge', {}, { as: 'hk', take: { challenge: 'body.id' } }),
  post('a code which is refused', '/factors/{{factor}}/verify', { challenge_id: '{{challenge}}', code: '{{totp}}' }, { as: 'hk', hooks: { mfa_verification_attempt: answer('{"decision":"reject"}') } }),
  get('every session ended', '/user', { as: 'hk' }),
  post('somebody who may not be a user', '/signup', { email: 'b{{u}}@example.com', password: PASSWORD }, { hooks: MEMBERS }),
  post('a code for somebody who may not be a user', '/otp', { email: 'c{{u}}@example.com' }, { hooks: MEMBERS }),
  post('a phone which may not be a user', '/otp', { phone: '1444{{u}}' }, { hooks: MEMBERS }),
  post('the admin makes anybody', '/admin/users', { email: 'd{{u}}@example.com', password: PASSWORD }, { as: 'service', hooks: MEMBERS }),
  post('an invitation of somebody who may not be a user', '/invite', { email: 'e{{u}}@example.com' }, { as: 'service', hooks: MEMBERS }),
  ...['invite', 'magiclink'].map((type) => post(`a link (${type}) for somebody who may not be a user`, '/admin/generate_link', { type, email: `${type}{{u}}@example.com` }, { as: 'service', hooks: MEMBERS })),
  post('a link (signup) for somebody who may not be a user', '/admin/generate_link', { type: 'signup', email: 'signup{{u}}@example.com', password: PASSWORD }, { as: 'service', hooks: MEMBERS }),
  post('a link for somebody new', '/admin/generate_link', { type: 'invite', email: 'j{{u}}@example.com' }, { as: 'service' }),
  post('a link for somebody who is there', '/admin/generate_link', { type: 'recovery', email: 'hk{{u}}@example.com', redirect_to: 'http://localhost:3000/new' }, { as: 'service' }),
  post('a link (recovery) for nobody', '/admin/generate_link', { type: 'recovery', email: 'nobody{{u}}@example.com' }, { as: 'service' }),
  post('the hook of new users fails', '/signup', { email: 'f{{u}}@example.com', password: PASSWORD }, { hooks: { before_user_created: answer('{}', 500) } }),
  post('the hook after a new user fails', '/signup', { email: 'g{{u}}@example.com', password: PASSWORD }, { hooks: { after_user_created: answer('{}', 500) } }),
  post('the new user stays', '/resend', { type: 'signup', email: 'g{{u}}@example.com' }),
  post('the hook after a new user refuses', '/otp', { email: 'h{{u}}@example.com' }, { hooks: { after_user_created: answer('{"error":{"http_code":403,"message":"Too late"}}') } }),
  post('the hook after an invitation fails', '/invite', { email: 'i{{u}}@example.com' }, { as: 'service', hooks: { after_user_created: answer('{}', 500) } }),
])

const SQL = `CREATE SCHEMA IF NOT EXISTS flows;
GRANT USAGE ON SCHEMA flows TO supabase_auth_admin;
CREATE OR REPLACE FUNCTION flows.sent(event jsonb) RETURNS void LANGUAGE sql AS $$ SELECT NULL $$;
CREATE OR REPLACE FUNCTION flows.refused(event jsonb) RETURNS jsonb LANGUAGE sql AS $$ SELECT '{"error":{"http_code":422,"message":"Blocked by the database"}}'::jsonb $$;
CREATE OR REPLACE FUNCTION flows.raised(event jsonb) RETURNS jsonb LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'no provider'; END $$;
CREATE OR REPLACE FUNCTION flows.slow(event jsonb) RETURNS jsonb LANGUAGE plpgsql AS $$ BEGIN PERFORM pg_sleep(4); RETURN '{}'::jsonb; END $$;
CREATE OR REPLACE FUNCTION flows.claims(event jsonb) RETURNS jsonb LANGUAGE sql AS $$ SELECT jsonb_set(event, '{claims,app_metadata,plan}', '"gold"') $$;
CREATE OR REPLACE FUNCTION flows.members(event jsonb) RETURNS jsonb LANGUAGE sql AS $$
  SELECT CASE WHEN event->'user'->>'phone' <> '' OR event->'user'->>'email' LIKE '%@example.com' THEN '{}'::jsonb
    ELSE '{"error":{"http_code":403,"message":"Only people of example.com"}}'::jsonb END $$;
CREATE OR REPLACE FUNCTION flows.refuses() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN
  IF TG_OP = 'DELETE' THEN
    IF OLD.raw_user_meta_data->>'stays' = 'yes' THEN RAISE EXCEPTION 'has work here'; END IF;
    RETURN OLD;
  END IF;
  IF NEW.email LIKE 'raised%' OR NEW.raw_user_meta_data->>'raised' = 'yes' THEN RAISE EXCEPTION 'not with us'; END IF;
  IF NEW.email LIKE 'coded%' THEN RAISE SQLSTATE 'PT403' USING MESSAGE = 'not here'; END IF;
  IF NEW.email LIKE 'double%' THEN RAISE unique_violation USING MESSAGE = 'one is enough'; END IF;
  RETURN NEW; END $$;
CREATE OR REPLACE TRIGGER flows_refuses BEFORE INSERT OR UPDATE OR DELETE ON auth.users FOR EACH ROW EXECUTE FUNCTION flows.refuses();
GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA flows TO supabase_auth_admin;`
const inside = [
  scenario('functions of the database', [inDatabase('send_email', 'sent'), inDatabase('send_sms', 'refused'), inDatabase('custom_access_token', 'claims'), inDatabase('before_user_created', 'members')], [
    post('sign up', '/signup', { email: 'db{{u}}@example.com', password: PASSWORD }),
    post('somebody who may not be a user', '/signup', { email: 'db{{u}}@elsewhere.org', password: PASSWORD }),
    post('the admin makes a user', '/admin/users', { email: 'dc{{u}}@example.com', password: PASSWORD, email_confirm: true }, { as: 'service' }),
    post('claims of the project', '/token?grant_type=password', { email: 'dc{{u}}@example.com', password: PASSWORD }),
    post('an SMS which is refused', '/otp', { phone: '1777{{u}}' }),
  ]),
  scenario('a function which fails', [inDatabase('send_email', 'raised'), inDatabase('send_sms', 'slow')], [
    post('a mail', '/signup', { email: 'dr{{u}}@example.com', password: PASSWORD }),
    post('an SMS', '/otp', { phone: '1778{{u}}' }),
  ]),
  scenario('a function which is not there', [inDatabase('send_email', 'nowhere')], [
    post('a mail', '/signup', { email: 'dn{{u}}@example.com', password: PASSWORD }),
  ]),
]

// Links of mails in a flow of PKCE (supabase-js with `flowType: 'pkce'`, the default of @supabase/ssr) : the link
// leads back with a code (`?code=`), which the app exchanges with its verifier (`exchangeCodeForSession`).
const VERIFIER = 'sample-pkce-code-verifier-not-real-0123456789-abcdefgh'
const CHALLENGE = createHash('sha256').update(VERIFIER).digest('base64url')
const flow = { code_challenge: CHALLENGE, code_challenge_method: 's256' }
const LINK = { take: { link: 'send_email.email_data.token_hash' } }
const BACK = (more = {}) => ({ as: 'nobody', take: { code: 'location.code' }, ...more })
const exchange = (name, more) => post(name, '/token?grant_type=pkce', { auth_code: '{{code}}', code_verifier: VERIFIER }, more)
const back = encodeURIComponent(PAGE)
const pkce = scenario('links of a flow of PKCE', [overHttp('send_email')], [
  post('sign up', `/signup?redirect_to=${back}`, { email: 'pk{{u}}@example.com', password: PASSWORD, ...flow }, LINK),
  get('the link of the sign-up', `/verify?token={{link}}&type=signup&redirect_to=${PAGE}`, BACK()),
  post('its code with another verifier', '/token?grant_type=pkce', { auth_code: '{{code}}', code_verifier: 'another-verifier-of-the-sample-not-real-0123456789' }),
  exchange('its code', session('pk')),
  exchange('its code again'),
  post('a magic link', `/otp?redirect_to=${back}`, { email: 'pk{{u}}@example.com', create_user: false, ...flow }, LINK),
  get('the link of the magic link', `/verify?token={{link}}&type=magiclink&redirect_to=${PAGE}`, BACK()),
  exchange('the code of the magic link'),
  post('a magic link, its code typed', '/otp', { email: 'pk{{u}}@example.com', create_user: false, ...flow }, MAIL),
  post('the code typed', '/verify', { type: 'email', email: 'pk{{u}}@example.com', token: '{{code}}' }),
  post('a password is forgotten', `/recover?redirect_to=${back}`, { email: 'pk{{u}}@example.com', ...flow }, LINK),
  get('the link of the forgotten password', `/verify?token={{link}}&type=recovery&redirect_to=${PAGE}`, BACK()),
  exchange('the code of the forgotten password'),
  post('a code for somebody new', `/otp?redirect_to=${back}`, { email: 'pknew{{u}}@example.com', ...flow }, LINK),
  get('the link of somebody new', `/verify?token={{link}}&type=signup&redirect_to=${PAGE}`, BACK()),
  exchange('the code of somebody new'),
  post('a challenge of no known method', '/otp', { email: 'pk{{u}}@example.com', code_challenge: CHALLENGE, code_challenge_method: 'md5' }),
  post('a sign-up with a challenge of no known method', '/signup', { email: 'pkmd5{{u}}@example.com', password: PASSWORD, code_challenge: CHALLENGE, code_challenge_method: 'md5' }),
  post('a forgotten password with a challenge of no known method', '/recover', { email: 'pk{{u}}@example.com', code_challenge: CHALLENGE, code_challenge_method: 'md5' }),
  post('a challenge without its method', '/otp', { email: 'pk{{u}}@example.com', code_challenge: CHALLENGE }),
  post('a method without a challenge', '/otp', { email: 'pk{{u}}@example.com', code_challenge_method: 's256' }),
])

// Auth as the OAuth server of a project : a program registers, a user says yes on the page of the project, the program
// exchanges its code and renews its tokens.
const CLIENT = 'https://client.example.com/callback'
const APPLICATION = { redirect_uris: [CLIENT, 'http://localhost:33418/cb'], client_name: 'Sample client {{u}}', client_uri: 'https://client.example.com', token_endpoint_auth_method: 'none' }
const register = (name, body, more = {}) => post(name, '/oauth/clients/register', body, { as: 'nobody', ...more })
const authorize = (name, query, more = {}) => get(name, `/oauth/authorize?${new URLSearchParams({ client_id: '{{public}}', redirect_uri: CLIENT, response_type: 'code', scope: 'openid email profile phone', state: 'a b&c', code_challenge: CHALLENGE, code_challenge_method: 'S256', ...query }).toString().replaceAll('%7B', '{').replaceAll('%7D', '}')}`, { as: 'nobody', ...more })
const REQUEST = { take: { request: 'location.authorization_id' } }
const page = (name, more = {}) => get(name, '/oauth/authorizations/{{request}}', { as: 'pa', ...more })
const decides = (name, action, more = {}) => post(name, '/oauth/authorizations/{{request}}/consent', { action }, { as: 'pa', ...more })
const GO = { take: { back: 'body.redirect_url' } }
const tokens = (name, form, more = {}) => ({ name, method: 'POST', path: '/oauth/token', form, as: 'nobody', ...more })
const ofCode = { grant_type: 'authorization_code', code: '{{back.code}}', client_id: '{{public}}', redirect_uri: CLIENT, code_verifier: VERIFIER }
const basic = (pair) => ({ headers: { authorization: `{{basic:${pair}}}` } })
const oauth = scenario('the OAuth server of a project', [], [
  get('where everything is', '/.well-known/openid-configuration', { as: 'nobody' }),
  get('where everything is, for OAuth', '/.well-known/oauth-authorization-server', { as: 'nobody' }),
  // The programs.
  register('a program registers itself', APPLICATION, { take: { public: 'body.client_id' } }),
  register('a program with a secret', { redirect_uris: [CLIENT], grant_types: ['authorization_code'] }, { take: { basic: 'body.client_id', basicsecret: 'body.client_secret' } }),
  register('a program which sends its secret in the body', { redirect_uris: [CLIENT], token_endpoint_auth_method: 'client_secret_post', logo_uri: 'https://client.example.com/logo.png' }, { take: { posted: 'body.client_id', postedsecret: 'body.client_secret' } }),
  register('a program without an address', { client_name: 'x' }),
  register('a program with no address in its list', { redirect_uris: [] }),
  register('a program with too many addresses', { redirect_uris: Array.from({ length: 11 }, (_, at) => `https://client.example.com/${at}`) }),
  ...Object.entries({ 'no scheme': 'nowhere', 'no host': 'com.example.app:/cb', 'an address without TLS': 'http://client.example.com/cb', 'a script': 'javascript://x/alert(1)', 'a fragment': 'https://client.example.com/cb#x', 'nothing': '' })
    .map(([name, uri]) => register(`an address of a program : ${name}`, { redirect_uris: [uri] })),
  register('an address of an app', { redirect_uris: ['cursor://anysphere.cursor-mcp/oauth/callback'], client_type: 'public' }),
  register('a grant there is not', { redirect_uris: [CLIENT], grant_types: ['client_credentials'] }),
  register('a way to prove who it is there is not', { redirect_uris: [CLIENT], token_endpoint_auth_method: 'private_key_jwt' }),
  register('a kind of program there is not', { redirect_uris: [CLIENT], client_type: 'other' }),
  register('a kind which is not its way', { redirect_uris: [CLIENT], client_type: 'public', token_endpoint_auth_method: 'client_secret_post' }),
  register('a site which is no address', { redirect_uris: [CLIENT], client_uri: 'nowhere' }),
  register('a logo which is no address', { redirect_uris: [CLIENT], logo_uri: 'nowhere' }),
  register('addresses which are no list', { redirect_uris: CLIENT }),
  register('a name which is too long', { redirect_uris: [CLIENT], client_name: 'x'.repeat(1025) }),
  // The user.
  post('the admin makes a user', '/admin/users', { email: 'oa{{u}}@example.com', phone: '1559{{u}}', password: PASSWORD, email_confirm: true, user_metadata: { name: 'Ann', avatar_url: 'https://client.example.com/a.png', username: 'ann' } }, { as: 'service', take: { userid: 'body.id' } }),
  post('the admin makes another user', '/admin/users', { email: 'ob{{u}}@example.com', password: PASSWORD, email_confirm: true }, { as: 'service' }),
  post('the user signs in', '/token?grant_type=password', { email: 'oa{{u}}@example.com', password: PASSWORD }, { take: { pa: 'body.access_token', ofuser: 'body.refresh_token' } }),
  post('the other user signs in', '/token?grant_type=password', { email: 'ob{{u}}@example.com', password: PASSWORD }, session('pb')),
  // The request.
  authorize('a request without a program', { client_id: '' }),
  authorize('a request without an address', { redirect_uri: '' }),
  authorize('a request of a program which is none', { client_id: 'nobody' }),
  authorize('a request of a program nobody knows', { client_id: '11111111-1111-4111-8111-111111111111' }),
  authorize('a request to another address', { redirect_uri: 'https://elsewhere.example.com/cb' }),
  authorize('a request for a token', { response_type: 'token' }),
  authorize('a request for a scope there is not', { scope: 'openid admin' }),
  authorize('a request without a challenge', { code_challenge: '' }),
  authorize('a request without the method of its challenge', { code_challenge_method: '' }),
  authorize('a request with a method there is not', { code_challenge_method: 'md5' }),
  authorize('a request with a short challenge', { code_challenge: 'short' }),
  authorize('a request for a resource which is no address', { resource: 'nowhere' }),
  authorize('a request for a resource with a query', { resource: 'https://client.example.com/?a=1' }),
  authorize('a request for a resource with a fragment', { resource: 'https://client.example.com/#a' }),
  authorize('a request', { nonce: 'n-0', resource: 'https://client.example.com/mcp' }, REQUEST),
  // The page.
  page('the page without a user', { as: undefined }),
  page('the page with no token', { as: 'nobody' }),
  page('the page from another site', { headers: { origin: 'https://elsewhere.example.com' } }),
  page('the page from another port of this machine', { headers: { origin: 'http://localhost:5999' } }),
  page('the page of the user again'),
  page('the page of another user', { as: 'pb' }),
  get('the page of no request', '/oauth/authorizations/abcdefghijklmnopqrstuvwxyz234567', { as: 'pa' }),
  decides('the other user says yes', 'approve', { as: 'pb' }),
  decides('the user says something else', 'maybe'),
  decides('yes from another site', 'approve', { headers: { origin: 'https://elsewhere.example.com' } }),
  decides('the user says yes', 'approve', GO),
  decides('the user says yes again', 'approve'),
  page('the page of a request which was answered'),
  // The tokens.
  tokens('a code with another verifier', { ...ofCode, code_verifier: 'another-verifier-of-the-sample-not-real-0123456789' }),
  tokens('a code without its verifier', { ...ofCode, code_verifier: '' }),
  tokens('a code with another address', { ...ofCode, redirect_uri: 'http://localhost:33418/cb' }),
  tokens('a code which is none', { ...ofCode, code: 'nope' }),
  tokens('no code', { ...ofCode, code: '' }),
  tokens('no grant', { ...ofCode, grant_type: '' }),
  tokens('a grant there is not', { ...ofCode, grant_type: 'password' }),
  tokens('no program', { ...ofCode, client_id: '' }),
  tokens('a program which is none', { ...ofCode, client_id: 'nobody' }),
  tokens('a program nobody knows', { ...ofCode, client_id: '11111111-1111-4111-8111-111111111111' }),
  tokens('a public program with a secret', { ...ofCode, client_secret: 'x' }),
  tokens('a program without its secret', { ...ofCode, client_id: '{{basic}}' }),
  tokens('a program with a wrong secret', ofCode, basic('basic:u')),
  tokens('a program which proves itself another way', { ...ofCode, client_id: '{{basic}}', client_secret: '{{basicsecret}}' }),
  tokens('the code of another program', ofCode, basic('basic:basicsecret')),
  post('the code for another resource', '/oauth/token', { ...ofCode, resource: 'https://client.example.com/other' }, { as: 'nobody' }),
  tokens('the code', ofCode, { take: { program: 'body.access_token', refresh: 'body.refresh_token', id: 'body.id_token' } }),
  tokens('the code again', ofCode),
  get('what the token says', '/oauth/userinfo', { as: 'program', bare: true }),
  get('what a token of the user says', '/oauth/userinfo', { as: 'pa', bare: true }),
  get('no token says nothing', '/oauth/userinfo', { as: 'nobody' }),
  get('the program reads the user', '/user', { as: 'program' }),
  put('the program changes the user', { data: { a: 1 } }, 'program'),
  post('the program signs the user out', '/logout', {}, { as: 'program' }),
  get('the program lists what the user allowed', '/user/oauth/grants', { as: 'program' }),
  tokens('new tokens', { grant_type: 'refresh_token', refresh_token: '{{refresh}}', client_id: '{{public}}' }, { take: { refresh: 'body.refresh_token' } }),
  tokens('new tokens without the old one', { grant_type: 'refresh_token', client_id: '{{public}}' }),
  tokens('new tokens for a token there is not', { grant_type: 'refresh_token', refresh_token: 'nothere', client_id: '{{public}}' }),
  tokens('new tokens of another program', { grant_type: 'refresh_token', refresh_token: '{{refresh}}', client_id: '{{posted}}', client_secret: '{{postedsecret}}' }),
  tokens('new tokens for a grant the program has not', { grant_type: 'refresh_token', refresh_token: '{{refresh}}' }, basic('basic:basicsecret')),
  post('the user renews the tokens of the program', '/token?grant_type=refresh_token', { refresh_token: '{{refresh}}' }),
  tokens('the program renews the tokens of the user', { grant_type: 'refresh_token', refresh_token: '{{ofuser}}', client_id: '{{public}}' }),
  // The same program again.
  authorize('the same program again', { scope: 'email' }, REQUEST),
  page('the page goes on at once', GO),
  tokens('its code', { ...ofCode, client_id: '{{public}}' }),
  authorize('the same program for more', { scope: 'email offline_access', state: '' }, REQUEST),
  page('the user is asked again'),
  decides('the user says no', 'deny', GO),
  authorize('a program with a secret asks', { client_id: '{{basic}}', scope: '', state: '' }, REQUEST),
  page('its page'),
  decides('the user says yes to it', 'approve', GO),
  tokens('its code with its secret', { ...ofCode, client_id: '' }, basic('basic:basicsecret')),
  authorize('a program asks which sends its secret in the body', { client_id: '{{posted}}', scope: 'openid', code_challenge: VERIFIER, code_challenge_method: 'plain' }, REQUEST),
  page('the page of that one'),
  decides('the user says yes to that one', 'approve', GO),
  post('its code as JSON', '/oauth/token', { ...ofCode, client_id: '{{posted}}', client_secret: '{{postedsecret}}' }, { as: 'nobody' }),
  // What the user allowed.
  get('what the user allowed', '/user/oauth/grants', { as: 'pa' }),
  { name: 'the user takes nothing back', method: 'DELETE', path: '/user/oauth/grants', as: 'pa' },
  { name: 'the user takes it back from nobody', method: 'DELETE', path: '/user/oauth/grants?client_id=nobody', as: 'pa' },
  { name: 'the user takes it back', method: 'DELETE', path: '/user/oauth/grants?client_id={{public}}', as: 'pa' },
  { name: 'the user takes it back again', method: 'DELETE', path: '/user/oauth/grants?client_id={{public}}', as: 'pa' },
  get('the token of the program after it', '/oauth/userinfo', { as: 'program', bare: true }),
  tokens('new tokens after it', { grant_type: 'refresh_token', refresh_token: '{{refresh}}', client_id: '{{public}}' }),
  // The admin.
  get('the admin lists programs as a user', '/admin/oauth/clients', { as: 'pa' }),
  post('the admin registers a program', '/admin/oauth/clients', { redirect_uris: [CLIENT], client_name: 'Of the admin' }, { as: 'service', take: { made: 'body.client_id' } }),
  get('the admin reads it', '/admin/oauth/clients/{{made}}', { as: 'service' }),
  { name: 'the admin changes nothing of it', method: 'PUT', path: '/admin/oauth/clients/{{made}}', body: {}, as: 'service' },
  { name: 'the admin changes it', method: 'PUT', path: '/admin/oauth/clients/{{made}}', body: { client_name: 'Another name', redirect_uris: ['https://client.example.com/new'], token_endpoint_auth_method: 'client_secret_post' }, as: 'service' },
  { name: 'the admin makes it prove nothing', method: 'PUT', path: '/admin/oauth/clients/{{made}}', body: { token_endpoint_auth_method: 'none' }, as: 'service' },
  { name: 'the admin gives it no address', method: 'PUT', path: '/admin/oauth/clients/{{made}}', body: { redirect_uris: [] }, as: 'service' },
  post('the admin gives it another secret', '/admin/oauth/clients/{{made}}/regenerate_secret', {}, { as: 'service' }),
  post('another secret for a program without one', '/admin/oauth/clients/{{public}}/regenerate_secret', {}, { as: 'service' }),
  { name: 'the admin removes it', method: 'DELETE', path: '/admin/oauth/clients/{{made}}', as: 'service' },
  get('the admin reads it once it went', '/admin/oauth/clients/{{made}}', { as: 'service' }),
  get('the admin reads a program which is none', '/admin/oauth/clients/nobody', { as: 'service' }),
  // Somebody who is banned.
  { name: 'the admin bans the user', method: 'PUT', path: '/admin/users/{{userid}}', body: { ban_duration: '24h' }, as: 'service' },
  get('a banned user', '/user', { as: 'pa' }),
], {
  GOTRUE_OAUTH_SERVER_ENABLED: 'true', GOTRUE_OAUTH_SERVER_ALLOW_DYNAMIC_REGISTRATION: 'true', GOTRUE_OAUTH_SERVER_AUTHORIZATION_PATH: '/#/oauth/consent',
  GOTRUE_JWT_KEYS: signingKeys(), GOTRUE_JWT_VALID_METHODS: 'HS256,ES256',
}, `${CONFIG}\n[auth.oauth_server]\nenabled = true\nallow_dynamic_registration = true\nauthorization_url_path = "/#/oauth/consent"\n`)
const closed = scenario('an OAuth server which is off', [], [
  get('where everything is', '/.well-known/openid-configuration', { as: 'nobody' }),
  get('where everything is, for OAuth', '/.well-known/oauth-authorization-server', { as: 'nobody' }),
  register('a program registers itself', APPLICATION),
  get('the admin lists programs', '/admin/oauth/clients', { as: 'service' }),
])
const invited = scenario('an OAuth server whose programs an admin registers', [], [
  get('where everything is', '/.well-known/openid-configuration', { as: 'nobody' }),
  register('a program registers itself', APPLICATION),
], { GOTRUE_OAUTH_SERVER_ENABLED: 'true' }, `${CONFIG}\n[auth.oauth_server]\nenabled = true\n`)
// A project which asks nobody to confirm an address, and whose database refuses some people (`flows.refuses`).
const withPassword = (name, email, more) => post(name, '/token?grant_type=password', { email, password: PASSWORD }, more)
const refusing = scenario('no confirmation, and a database which refuses', [], [
  post('sign up', '/signup', { email: 'ac{{u}}@example.com', password: PASSWORD, data: { first_name: 'Ann' } }, { take: { ann: 'body.access_token', renew: 'body.refresh_token', annid: 'body.user.id' } }),
  get('the user', '/user', { as: 'ann' }),
  withPassword('sign in', 'ac{{u}}@example.com'),
  put('another address', { email: 'ad{{u}}@example.com' }, 'ann'),
  put('what the database refuses', { data: { raised: 'yes' } }, 'ann'),
  ...['raised', 'coded', 'double'].flatMap((who) => [
    post(`sign up, ${who}`, '/signup', { email: `${who}{{u}}@example.com`, password: PASSWORD }),
    post(`the admin makes a user, ${who}`, '/admin/users', { email: `${who}{{u}}@example.com`, password: PASSWORD, email_confirm: true }, { as: 'service' }),
    post(`a code for somebody new, ${who}`, '/otp', { email: `${who}{{u}}@example.com` }),
    post(`an invitation, ${who}`, '/invite', { email: `${who}{{u}}@example.com` }, { as: 'service' }),
    post(`a link, ${who}`, '/admin/generate_link', { type: 'signup', email: `${who}{{u}}@example.com`, password: PASSWORD }, { as: 'service' }),
  ]),
  { name: 'the admin changes what the database refuses', method: 'PUT', path: '/admin/users/{{annid}}', body: { user_metadata: { raised: 'yes' } }, as: 'service' },
  { name: 'the admin says the user stays', method: 'PUT', path: '/admin/users/{{annid}}', body: { user_metadata: { stays: 'yes' } }, as: 'service' },
  { name: 'the admin removes a user who stays', method: 'DELETE', path: '/admin/users/{{annid}}', as: 'service' },
  { name: 'the admin bans the user', method: 'PUT', path: '/admin/users/{{annid}}', body: { ban_duration: '24h', user_metadata: { stays: 'no' } }, as: 'service' },
  post('a banned user renews', '/token?grant_type=refresh_token', { refresh_token: '{{renew}}' }),
  withPassword('a banned user signs in', 'ad{{u}}@example.com'),
  { name: 'the admin removes the user', method: 'DELETE', path: '/admin/users/{{annid}}', as: 'service' },
  { name: 'the admin removes the user again', method: 'DELETE', path: '/admin/users/{{annid}}', as: 'service' },
], { GOTRUE_MAILER_AUTOCONFIRM: 'true' }, CONFIG.replace('enable_confirmations = true', 'enable_confirmations = false'))
// Somebody signs up with the address of another person, who never confirms it ; its owner comes later, by a mail. The password
// which was set before must not open the account then.
const user = (name, as) => get(name, '/user', { as })
const older = (which, off) => [
  post(`${which} : sign up`, '/signup', { email: `${which}{{u}}@example.com`, password: PASSWORD, data: { from: 'the first' } }, off ? {} : MAIL),
  post(`${which} : sign up with another password`, '/signup', { email: `${which}{{u}}@example.com`, password: 'Another-Passw0rd!', data: { from: 'the second' } }, off ? {} : MAIL),
  withPassword(`${which} : the first password before the mail`, `${which}{{u}}@example.com`),
]
const HOLD = 'the admin makes a user nobody confirmed'
const held = (which) => post(`${which} : ${HOLD}`, '/admin/users', { email: `${which}{{u}}@example.com`, password: PASSWORD, user_metadata: { from: 'the admin' } }, { as: 'service' })
const byMail = (which, type) => post(`${which} : the code of the mail`, '/verify', { type, email: `${which}{{u}}@example.com`, token: '{{code}}' }, session(which))
const after = (which) => [user(`${which} : the user then`, which), withPassword(`${which} : the first password after the mail`, `${which}{{u}}@example.com`)]
const unconfirmed = scenario('accounts nobody confirmed', [overHttp('send_email')], [
  ...older('link'),
  post('link : a magic link', '/otp', { email: 'link{{u}}@example.com' }, MAIL),
  byMail('link', 'email'),
  ...after('link'),
  ...older('forgot'),
  post('forgot : a password is forgotten', '/recover', { email: 'forgot{{u}}@example.com' }, MAIL),
  byMail('forgot', 'recovery'),
  ...after('forgot'),
  held('held'),
  post('held : a magic link which makes nobody', '/otp', { email: 'held{{u}}@example.com', create_user: false }, MAIL),
  byMail('held', 'email'),
  ...after('held'),
])
const withoutCodes = CONFIG.replace('enable_confirmations = true', 'enable_confirmations = false')
const nobodyHasTo = scenario('nobody has to confirm', [overHttp('send_email')], [
  post('fresh : a magic link', '/otp', { email: 'fresh{{u}}@example.com', data: { from: 'the link' } }, MAIL),
  byMail('fresh', 'email'),
  user('fresh : the user then', 'fresh'),
  post('fresh : a magic link again', '/otp', { email: 'fresh{{u}}@example.com' }, MAIL),
  post('fresh : its code as the one of a magic link', '/verify', { type: 'magiclink', email: 'fresh{{u}}@example.com', token: '{{code}}' }),
  held('link'),
  post('link : a magic link', '/otp', { email: 'link{{u}}@example.com' }, MAIL),
  byMail('link', 'email'),
  ...after('link'),
  held('forgot'),
  post('forgot : a password is forgotten', '/recover', { email: 'forgot{{u}}@example.com' }, MAIL),
  byMail('forgot', 'recovery'),
  ...after('forgot'),
  held('signs'),
  withPassword('signs : a sign-in before', 'signs{{u}}@example.com'),
  post('signs : sign up with another password', '/signup', { email: 'signs{{u}}@example.com', password: 'Another-Passw0rd!', data: { from: 'the sign-up' } }, session('signs')),
  ...after('signs'),
  post('signs : sign up again', '/signup', { email: 'signs{{u}}@example.com', password: PASSWORD }),
], { GOTRUE_MAILER_AUTOCONFIRM: 'true' }, withoutCodes)
const byPhone = (which, number) => [
  post(`${which} : a code by phone`, '/otp', { phone: `${number}{{u}}`, data: { from: 'the code' } }, SMS),
  post(`${which} : the code of the SMS`, '/verify', { type: 'sms', phone: `${number}{{u}}`, token: '{{code}}' }, session(which)),
  user(`${which} : the user then`, which),
]
const withPhone = (name, number) => post(name, '/token?grant_type=password', { phone: `${number}{{u}}`, password: PASSWORD })
const heldPhone = (which, number) => post(`${which} : ${HOLD}`, '/admin/users', { phone: `${number}{{u}}`, password: PASSWORD, user_metadata: { from: 'the admin' } }, { as: 'service' })
const phones = scenario('phones nobody confirmed', [overHttp('send_sms')], [
  post('sms : sign up', '/signup', { phone: '1601{{u}}', password: PASSWORD, data: { from: 'the first' } }, SMS),
  withPhone('sms : the first password before the code', '1601'),
  ...byPhone('sms', '1601'),
  withPhone('sms : the first password after the code', '1601'),
])
const noPhoneHasTo = scenario('no phone has to be confirmed', [overHttp('send_sms')], [
  ...byPhone('fresh', '1602'),
  heldPhone('held', '1603'),
  withPhone('held : a sign-in before', '1603'),
  ...byPhone('held', '1603'),
  withPhone('held : the first password after the code', '1603'),
  heldPhone('signs', '1604'),
  post('signs : sign up with another password', '/signup', { phone: '1604{{u}}', password: 'Another-Passw0rd!', data: { from: 'the sign-up' } }, session('signs')),
  user('signs : the user then', 'signs'),
  withPhone('signs : the first password', '1604'),
  post('signs : sign up again', '/signup', { phone: '1604{{u}}', password: PASSWORD }),
], { GOTRUE_SMS_AUTOCONFIRM: 'true' }, CONFIG.replace('enable_signup = true\nenable_confirmations = true', 'enable_signup = true\nenable_confirmations = false'))
const members = scenario('nobody signs up', [overHttp('send_email')], [
  held('held'),
  post('held : a magic link', '/otp', { email: 'held{{u}}@example.com' }),
  post('held : a magic link which makes nobody', '/otp', { email: 'held{{u}}@example.com', create_user: false }),
  post('a magic link for nobody', '/otp', { email: 'nobody{{u}}@example.com' }),
  post('a magic link for nobody which makes nobody', '/otp', { email: 'nobody{{u}}@example.com', create_user: false }),
  post('held : a password is forgotten', '/recover', { email: 'held{{u}}@example.com' }, MAIL),
  byMail('held', 'recovery'),
  post('held : a magic link then', '/otp', { email: 'held{{u}}@example.com' }, MAIL),
  post('a code by phone for nobody', '/otp', { phone: '1605{{u}}' }),
  post('a code by phone for nobody which makes nobody', '/otp', { phone: '1605{{u}}', create_user: false }),
  heldPhone('phone', '1606'),
  post('phone : a code by phone', '/otp', { phone: '1606{{u}}' }),
], { GOTRUE_DISABLE_SIGNUP: 'true', GOTRUE_MAILER_AUTOCONFIRM: 'true' }, withoutCodes.replace('[auth]\n', '[auth]\nenable_signup = false\n'))
/** ID tokens are signed with a key of P-256 only, as the CLI gives GoTrue one. */
function signingKeys() {
  const { privateKey } = generateKeyPairSync('ec', { namedCurve: 'P-256' })
  const secret = Buffer.from(JWT_SECRET).toString('base64url')
  return JSON.stringify([
    { ...privateKey.export({ format: 'jwk' }), kid: 'sample', alg: 'ES256', use: 'sig', key_ops: ['sign', 'verify'] },
    { kty: 'oct', k: secret, kid: 'older', alg: 'HS256', use: 'sig', key_ops: ['verify'] },
  ])
}
const every = [codes, changes, one, answers, decisions, ...inside, pkce, oauth, closed, invited, refusing, unconfirmed, nobodyHasTo, phones, noPhoneHasTo, members]
const scenarios = every.filter((scenario) => !only || scenario.name === only)
if (!scenarios.length) throw new Error(`no scenario is named ${only}`)

// The hooks : each call is kept, and answered as the step says.
let heard = []
let says = {}
createServer(async (request, response) => {
  const pieces = []
  for await (const piece of request) pieces.push(piece)
  const name = request.url.slice(1)
  const sent = JSON.parse(Buffer.concat(pieces).toString())
  heard.push({ name, body: sent })
  let answer = says[name] ?? { status: 200, headers: JSON_TYPE, body: '{}' }
  if (answer === 'add') answer = { status: 200, headers: JSON_TYPE, body: JSON.stringify({ claims: { ...sent.claims, plan: 'gold' } }) }
  if (answer.delay) await new Promise((done) => setTimeout(done, answer.delay))
  if (answer.cut) return request.socket.destroy()
  response.writeHead(answer.status, answer.headers)
  response.end(answer.body || undefined)
}).listen(HOOKS, '127.0.0.1')

const encoded = (value) => Buffer.from(JSON.stringify(value)).toString('base64url')
function key(role) {
  const head = `${encoded({ alg: 'HS256', typ: 'JWT' })}.${encoded({ role, iss: 'supabase', exp: Math.floor(Date.now() / 1000) + 3600 })}`
  return `${head}.${createHmac('sha256', JWT_SECRET).update(head).digest('base64url')}`
}

// `{{back.code}}` is a value of the query of an address which was taken, `{{basic:id:secret}}` the header of two names.
const filled = (value, kept) => JSON.parse(JSON.stringify(value).replace(/\{\{([\w.:]+)\}\}/g, (_, said) => {
  const taken = (name) => {
    if (!(name in kept)) throw new Error(`nothing was taken as ${name}`)
    return kept[name]
  }
  if (said.startsWith('basic:')) return `Basic ${Buffer.from(said.slice(6).split(':').map(taken).join(':')).toString('base64')}`
  const [name, part] = said.split('.')
  return part ? new URL(taken(name)).searchParams.get(part) : taken(name)
}))

/** The code of an authenticator app for a secret, now (RFC 6238). */
function totp(secret) {
  const letters = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'
  const bits = [...secret].map((letter) => letters.indexOf(letter).toString(2).padStart(5, '0')).join('')
  const bytes = Buffer.from(bits.match(/.{8}/g).map((byte) => parseInt(byte, 2)))
  const counter = Buffer.alloc(8)
  counter.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30000)))
  const hash = createHmac('sha1', bytes).update(counter).digest()
  return String((hash.readUInt32BE(hash.at(-1) & 15) & 0x7fffffff) % 1e6).padStart(6, '0')
}
const at = (value, path) => path.split('.').reduce((value, part) => value?.[part], value)

/** What is new at every run, as its kind. The same as `same_kind` of `auth/flows_tests.rs`. */
function kind(value, name, u) {
  if (Array.isArray(value)) return value.map((one) => kind(one, name, u))
  if (value && typeof value === 'object') {
    return Object.fromEntries(Object.entries(value).filter(([name]) => name !== 'message_id').map(([name, one]) => [name, kind(one, name, u)]))
  }
  if (typeof value === 'number') return ['iat', 'exp', 'expires_at', 'timestamp', 'auth_time', 'updated_at'].includes(name) ? '<number>' : value
  if (typeof value !== 'string' || value === '') return value
  if (['access_token', 'refresh_token', 'id_token', 'client_secret', 'authorization_id'].includes(name)) return `<${name}>`
  if (['ip_address', 'qr_code', 'secret', 'uri'].includes(name)) return `<${name}>`
  if (['token', 'token_new', 'otp', 'email_otp'].includes(name) && /^\d{6}$/.test(value)) return '<code>'
  if (['token_hash', 'token_hash_new', 'hashed_token'].includes(name)) return value.startsWith('pkce_') ? 'pkce_<hash>' : '<hash>'
  if (/^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(value)) return '<uuid>'
  if (/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d/.test(value)) return value.startsWith('0001-') ? '<no time>' : '<time>'
  return value
    .replace(/(access_token|refresh_token|expires_at)=[^&]+/g, '$1=<$1>')
    .replace(/token=(pkce_)?[0-9a-f]{56}/, 'token=$1<hash>')
    .replace(/([?&]code=)[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}/, '$1<uuid>')
    .replace(/authorization_id=[a-z2-7]{32}/, 'authorization_id=<authorization_id>')
    .replace(/after \d+ seconds/, 'after <n> seconds')
    .replaceAll(`http://127.0.0.1:${HOOKS}/`, 'http://{{hooks}}/')
    .replaceAll(`http://host.docker.internal:${HOOKS}/`, 'http://{{hooks}}/')
    .replaceAll(`http://127.0.0.1:${PORT}`, '{{auth}}')
    .replaceAll(u, '{{u}}')
}

const docker = (...args) => execFileSync('docker', args, { stdio: ['ignore', 'pipe', 'pipe'] }).toString()
const NAME = 'am_record_gotrue'
const recorded = []
docker('run', '--rm', '--network', network, '--entrypoint', 'psql', postgres, owner, '-v', 'ON_ERROR_STOP=1', '-qc', SQL)
for (const one of scenarios) {
  try { docker('rm', '-f', NAME) } catch {}
  const env = JSON.parse(JSON.stringify(one.env).replaceAll('{{hooks}}', `host.docker.internal:${HOOKS}`))
  docker('run', '-d', '--name', NAME, '--network', network, '-p', `127.0.0.1:${PORT}:9999`, ...Object.entries(env).flatMap(([name, value]) => ['-e', `${name}=${value}`]), image)
  for (let tries = 0; ; tries++) {
    const up = await fetch(`http://127.0.0.1:${PORT}/health`).then((answer) => answer.ok, () => false)
    if (up) break
    if (tries > 100) throw new Error(`GoTrue does not start : ${docker('logs', NAME)}`)
    await new Promise((done) => setTimeout(done, 100))
  }
  const u = String(Date.now()).slice(-7)
  const kept = { u, anon: key('anon'), service: key('service_role') }
  // The first token GoTrue makes after its start has its `aud` as a list, the others as a text : one nobody looks at.
  says = { custom_access_token: 'add' }
  const admin = { method: 'POST', headers: { 'content-type': 'application/json', authorization: `Bearer ${kept.service}` } }
  const first = { email: `first${u}@example.com`, password: PASSWORD, email_confirm: true }
  await fetch(`http://127.0.0.1:${PORT}/admin/users`, { ...admin, body: JSON.stringify(first) })
  await fetch(`http://127.0.0.1:${PORT}/token?grant_type=password`, { ...admin, body: JSON.stringify(first) })
  const steps = []
  for (const step of one.steps) {
    heard = []
    says = step.hooks ?? {}
    if (kept.secret) kept.totp = totp(kept.secret)
    const { method, path, body, form, more } = filled({ method: step.method, path: step.path, body: step.body ?? null, form: step.form ?? null, more: step.headers ?? {} }, kept)
    const headers = { 'content-type': 'application/json', 'x-supabase-api-version': '2024-01-01' }
    if (form) headers['content-type'] = 'application/x-www-form-urlencoded'
    if (step.as !== 'nobody') headers.authorization = `Bearer ${kept[step.as ?? 'anon']}`
    Object.assign(headers, more)
    const reply = await fetch(`http://127.0.0.1:${PORT}${path}`, { method, headers, redirect: 'manual', body: form ? new URLSearchParams(form).toString() : body ? JSON.stringify(body) : undefined })
    const text = await reply.text()
    const said = text.startsWith('{') || text.startsWith('[') ? JSON.parse(text) : null
    // A call GoTrue gave up on may still be on its way.
    if (step.hooks && Object.values(step.hooks).some((hook) => hook.delay)) await new Promise((done) => setTimeout(done, 2000))
    const seen = Object.fromEntries(heard.map((call) => [call.name, call.body]))
    // The values of the address it sends the browser to (`location.code`).
    const location = reply.headers.get('location')
    const sentTo = Object.fromEntries(new URLSearchParams((location ?? '').split('?')[1]?.split('#')[0] ?? ''))
    for (const [name, where] of Object.entries(step.take ?? {})) {
      kept[name] = at({ body: said, location: sentTo, ...seen }, where)
      if (!kept[name]) throw new Error(`${one.name}, ${step.name} : no ${where} in ${text} ${JSON.stringify(heard)}`)
    }
    const answer = { status: reply.status, code: reply.headers.get('x-sb-error-code'), location: kind(reply.headers.get('location'), '', u), body: kind(said, '', u) }
    // What the tokens of a program claim.
    if (step.form && reply.status === 200) {
      const claims = (token) => kind(JSON.parse(Buffer.from(token.split('.')[1], 'base64url').toString()), '', u)
      answer.claims = Object.fromEntries(['access_token', 'id_token'].filter((name) => said[name]).map((name) => [name, claims(said[name])]))
    }
    steps.push({ ...step, answer, heard: heard.map((call) => ({ name: call.name, body: kind(call.body, '', u) })) })
    console.log(`${one.name} / ${step.name} : ${reply.status} ${answer.code ?? ''} ${heard.map((call) => call.name)}`)
  }
  recorded.push({ name: one.name, config: one.config, steps })
}
docker('rm', '-f', NAME)
// The scenarios which were not asked again stay as they are.
const file = fileURLToPath(new URL('flows.json', import.meta.url))
if (only) {
  const before = JSON.parse(readFileSync(file, 'utf8')).scenarios
  const at = before.findIndex((one) => one.name === only)
  before.splice(at < 0 ? before.length : at, at < 0 ? 0 : 1, ...recorded.splice(0))
  recorded.push(...before)
}
// A step is a line.
const line = (value) => JSON.stringify(value)
const written = recorded.map((one) => `  { "name": ${line(one.name)}, "config": ${line(one.config)}, "steps": [\n${one.steps.map((step) => `    ${line(step)}`).join(',\n')}\n  ] }`)
writeFileSync(file, `{\n"gotrue": ${line(image.split(':').pop())},\n"sql": ${line(SQL)},\n"scenarios": [\n${written.join(',\n')}\n]\n}\n`)
process.exit(0)
