//! The hooks of Auth : how they are read from the settings, how a call is signed. What they are sent and what they may
//! answer is compared with GoTrue in `flows_tests.rs`.

use super::*;

const SECRET: &str = "v1,whsec_c2FtcGxlLWhvb2stc2VjcmV0LW5vdC1yZWFsLTAxMjM=";
const SECOND: &str = "v1,whsec_c2Vjb25kLWhvb2stc2VjcmV0LW5vdC1yZWFsLTAxMjM=";

fn project(text: &str) -> Project {
    let env = |name: &str| (name == "HOOK_SECRET").then(|| SECRET.to_owned());
    Project::read(Some(text), None, &env).expect("the settings")
}

#[test]
fn the_claims_supabase_refuses_are_named() {
    let whole = json!({
        "aud": "authenticated", "exp": 10, "iat": 1, "sub": "u", "email": "", "phone": "", "role": "authenticated", "aal": "aal1",
        "session_id": "s", "is_anonymous": false, "amr": [], "user_metadata": {}, "mine": 5
    });
    let mut claims = whole.as_object().cloned().unwrap();
    assert!(wrong_claims(&claims).is_empty());
    claims.insert("aud".to_owned(), json!(["a", "b"]));
    assert!(wrong_claims(&claims).is_empty(), "a list of audiences");
    claims.remove("sub");
    claims.insert("aal".to_owned(), json!(2));
    claims.insert("exp".to_owned(), json!(1.5));
    let wrong = wrong_claims(&claims);
    assert_eq!(wrong[0], "(root): sub is required");
    assert!(wrong.contains(&"aal: Invalid type. Expected: string, given: integer".to_owned()), "{wrong:?}");
    assert!(wrong.contains(&"exp: Invalid type. Expected: integer, given: number".to_owned()), "{wrong:?}");
}

#[test]
fn hooks_are_read_from_the_settings() {
    let hooks = Hooks::of(&project(
        r#"
[auth.hook.custom_access_token]
enabled = true
uri = "pg-functions://postgres/public/custom_access_token_hook"

[auth.hook.send_sms]
enabled = true
uri = "http://host.docker.internal:54321/functions/v1/send-sms"
secrets = "env(HOOK_SECRET)"

[auth.hook.send_email]
enabled = false
uri = "https://example.com/mail"
"#,
    ));
    assert_eq!(hooks.iter().map(|(name, _)| name).collect::<Vec<_>>(), [Name::SendSms, Name::CustomAccessToken]);
    assert_eq!(hooks.get(Name::SendEmail), Ok(None), "it is off");
    let sms = hooks.get(Name::SendSms).unwrap().unwrap();
    assert_eq!(sms.target, Target::Url("http://host.docker.internal:54321/functions/v1/send-sms".to_owned()));
    assert_eq!(sms.secrets, [b"sample-hook-secret-not-real-0123".to_vec()]);
    let token = hooks.get(Name::CustomAccessToken).unwrap().unwrap();
    let wanted = Target::Function { schema: "public".to_owned(), name: "custom_access_token_hook".to_owned() };
    assert_eq!((&token.target, token.secrets.len()), (&wanted, 0), "a function of the database is not signed");
}

#[test]
fn a_hook_which_can_not_be_called_says_why() {
    let why = |lines: &str| {
        let hooks = Hooks::of(&project(&format!("[auth.hook.send_sms]\nenabled = true\n{lines}\n")));
        hooks.get(Name::SendSms).expect_err(lines).to_owned()
    };
    assert!(why("").contains("names no uri"));
    assert!(why("uri = \"https://example.com/sms\"").contains("has no secrets"));
    assert!(why("uri = \"https://example.com/sms\"\nsecrets = \"env(NOT_HERE)\"").contains("env(…)"));
    assert!(why("uri = \"https://example.com/sms\"\nsecrets = \"whsec_short\"").contains("v1,whsec_<base64>"));
    assert!(
        why("uri = \"http://example.com/sms\"\nsecrets = \"env(HOOK_SECRET)\"").contains("on the Internet : use https")
    );
    assert!(why("uri = \"ftp://example.com/sms\"\nsecrets = \"env(HOOK_SECRET)\"").contains("uri is https://"));
    assert!(why("uri = \"pg-functions://postgres/no_schema\"").contains("<schema>/<function>"));
    assert!(why("uri = \"not an address\"\nsecrets = \"env(HOOK_SECRET)\"").contains("no address"));
}

/// The example of the Standard Webhooks specification, and a call of GoTrue 2.199 signed while its secret changes.
#[test]
fn calls_are_signed_as_standard_webhooks_says() {
    let key = |text: &str| secrets_of(text, "").expect("a secret").remove(0);
    let spec = base64::engine::general_purpose::STANDARD.decode("MfKQ9r8GKYqrTwjUPD8ILPZIo2LaLaSw").unwrap();
    assert_eq!(
        signature(&[spec], "msg_p5jXN8AQM9LWM0D4loKWxJek", 1_614_265_330, r#"{"test": 2432232314}"#),
        "v1,g0hM9SsE+OTPJTGt/tmIKtSyZlE3uFJELVlNIOLJ1OE="
    );
    let recorded = r#"{"metadata":{"uuid":"6266b7dc-775b-4a83-87ec-73a3838151f7","time":"2026-12-15T20:20:48.164152821Z","name":"send-sms","ip_address":"192.168.147.1"},"user":{"id":"f027ac26-5df0-4c5c-a4e5-99f05b7d3c27","aud":"authenticated","role":"authenticated","email":"","phone":"19996048067","app_metadata":{"provider":"phone","providers":["phone"]},"user_metadata":{"email_verified":false,"phone_verified":false,"sub":"f027ac26-5df0-4c5c-a4e5-99f05b7d3c27"},"identities":[{"identity_id":"10e61695-7b6b-4a9e-8648-a60a310fbc5b","id":"f027ac26-5df0-4c5c-a4e5-99f05b7d3c27","user_id":"f027ac26-5df0-4c5c-a4e5-99f05b7d3c27","identity_data":{"email_verified":false,"phone_verified":false,"sub":"f027ac26-5df0-4c5c-a4e5-99f05b7d3c27"},"provider":"phone","last_sign_in_at":"2026-12-15T20:20:48.16134998Z","created_at":"2026-12-15T20:20:48.161363Z","updated_at":"2026-12-15T20:20:48.161363Z"}],"created_at":"2026-12-15T20:20:48.159449Z","updated_at":"2026-12-15T20:20:48.163752Z","is_anonymous":false},"sms":{"otp":"197950","phone":"19996048067"}}"#;
    assert_eq!(
        signature(&[key(SECRET), key(SECOND)], "743e1352-4bcb-4fe4-91d8-e6daa86657f8", 1_797_366_048, recorded),
        "v1,RnEtt8aKrmzhA4g5bRG/RTZdbLMohROyxofckmfLQ+M=, v1,2dJTKxKaDCdY8EGKhOk6A+sHkU5R1PRtvKEMNWlGEGM="
    );
    let both = secrets_of(&format!("{SECRET}|{SECOND}"), "").expect("two secrets");
    assert_eq!(both, [key(SECRET), key(SECOND)]);
}

#[test]
fn a_hook_of_the_project_itself_is_called_inside() {
    let app = tempfile::tempdir().unwrap();
    let folder = app.path().join("api_maker");
    std::fs::create_dir_all(&folder).unwrap();
    let config = "[api]\nexternal_url = \"https://api.example.com\"\n\n[db]\nurl = \"postgresql://p@127.0.0.1:1/p\"\n";
    std::fs::write(folder.join("config.toml"), config).unwrap();
    let context = Context::of_folder(&folder, &|_| None).unwrap();
    let own = |url: &str| own_function(&context, url);
    assert_eq!(own("https://api.example.com/functions/v1/send-sms").as_deref(), Some("send-sms"));
    assert_eq!(own("http://host.docker.internal:54321/functions/v1/send-sms").as_deref(), Some("send-sms"));
    assert_eq!(own("https://api.example.com/functions/v1/"), None);
    assert_eq!(own("https://api.example.com.evil.com/functions/v1/send-sms"), None);
    assert_eq!(own("https://hooks.example.com/functions/v1/send-sms"), None, "another server");
}
