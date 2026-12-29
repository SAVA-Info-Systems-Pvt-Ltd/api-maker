//! How often one address may knock at the doors of Auth (`[auth.rate_limit]`) : sign-ups, sign-ins, codes, tokens. Each door
//! counts for itself, as in GoTrue : a bucket which holds some tries and fills up again as fast as the settings say. What
//! comes when it is empty is refused with `429 over_request_rate_limit`.
//!
//! It is on where the settings of API Maker say so (`enabled = true`, which an import writes), and the project is reached from
//! the Internet : Supabase counts there too, and not on the machine of a developer. An address of this machine or of its
//! private network is a server of the project, which asks for many people at once : it is not counted. One which asks from
//! farther away with the secret key names the person it asks for in `sb-forwarded-for`, as for Supabase.

use std::collections::HashMap;
use std::net::IpAddr;

use parking_lot::Mutex;

use super::{AuthError, Result, Settings};
use crate::supabase::Asked;
use crate::supabase::keys::{Caller, KeyKind};

/// A door.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Door {
    /// A guest signs in.
    Guest,
    /// `POST /signup`.
    SignUp,
    /// `POST /otp`.
    Otp,
    /// `POST /magiclink`.
    MagicLink,
    /// `POST /recover`.
    Recover,
    /// `POST /resend`.
    Resend,
    /// `PUT /user`.
    User,
    /// `POST /token`.
    Token,
    /// `/verify`.
    Verify,
    /// The challenge of a second factor.
    Challenge,
    /// The code of a second factor.
    Factor,
    /// `POST /sso`.
    Sso,
    /// The answer of an identity provider.
    Assertion,
    /// The options of a passkey.
    Passkey,
}

/// The limits of a project.
#[derive(Debug, Default)]
pub struct Limits {
    /// Whether they are counted.
    on: bool,
    /// `anonymous_users`, in an hour.
    guests: f64,
    /// `sign_in_sign_ups`, in five minutes.
    sign_ups: f64,
    /// `token_refresh`, in five minutes.
    tokens: f64,
    /// `token_verifications`, in five minutes.
    verifications: f64,
    /// What is left for an address at a door, and since when.
    left: Mutex<HashMap<(Door, IpAddr), (f64, i64)>>,
}

/// What a bucket of GoTrue holds, whatever its limit is.
const BURST: f64 = 30.0;

/// The most buckets kept. Past them the full ones go, then the ones nobody touched for the longest time.
const MOST: usize = 20_000;

impl Limits {
    /// What the settings say.
    #[must_use]
    pub fn of(project: &am_supabase::config::Project) -> Self {
        let most = |name: &str, default: i64| {
            let set = project.number(&format!("auth.rate_limit.{name}")).unwrap_or(default);
            set.max(0) as f64
        };
        Self {
            on: project.flag("auth.rate_limit.enabled").unwrap_or(false) && !project.is_local(),
            guests: most("anonymous_users", 30),
            sign_ups: most("sign_in_sign_ups", 30),
            tokens: most("token_refresh", 150),
            verifications: most("token_verifications", 30),
            left: Mutex::default(),
        }
    }

    /// How many tries a door takes, how many come back in a second, and what it holds when it is full.
    fn of_door(&self, door: Door) -> (f64, f64) {
        const FIVE_MINUTES: f64 = 300.0;
        match door {
            Door::Guest => (self.guests / 3600.0, self.guests),
            Door::SignUp | Door::Otp | Door::MagicLink | Door::Recover | Door::Resend | Door::User => {
                (self.sign_ups / FIVE_MINUTES, BURST)
            }
            Door::Token => (self.tokens / FIVE_MINUTES, BURST),
            Door::Verify => (self.verifications / FIVE_MINUTES, BURST),
            Door::Challenge | Door::Factor => (15.0 / 60.0, BURST),
            Door::Sso | Door::Passkey => (30.0 / FIVE_MINUTES, BURST),
            Door::Assertion => (15.0 / FIVE_MINUTES, BURST),
        }
    }

    /// Whether an address may try a door now. The try is counted.
    fn takes(&self, door: Door, address: IpAddr, now: i64) -> bool {
        let (back, full) = self.of_door(door);
        let filled = |(left, since): (f64, i64)| (left + (now - since).max(0) as f64 * back).min(full);
        let mut left = self.left.lock();
        let had = left.get(&(door, address)).copied().map_or(full, filled);
        let may = had >= 1.0;
        if left.len() >= MOST && !left.contains_key(&(door, address)) {
            left.retain(|(door, _), held| {
                let (back, full) = self.of_door(*door);
                held.0 + (now - held.1).max(0) as f64 * back < full
            });
            if left.len() >= MOST
                && let Some(oldest) = left.iter().min_by_key(|(_, (_, since))| *since).map(|(whose, _)| *whose)
            {
                left.remove(&oldest);
            }
        }
        left.insert((door, address), (if may { had - 1.0 } else { had }, now));
        may
    }
}

/// The door a request comes to. (`GET /verify` : [`Door::Verify`].)
pub(super) fn door_of(asked: &Asked, path: &str) -> Option<Door> {
    let factor = |path: &str| {
        let rest = path.strip_prefix("/factors/")?;
        match rest.rsplit_once('/')?.1 {
            "verify" => Some(Door::Factor),
            "challenge" => Some(Door::Challenge),
            _ => None,
        }
    };
    match (asked.method.as_str(), path) {
        ("POST", "/signup") => Some(if is_of_a_guest(&asked.body) { Door::Guest } else { Door::SignUp }),
        ("POST", "/otp") => Some(Door::Otp),
        ("POST", "/magiclink") => Some(Door::MagicLink),
        ("POST", "/recover") => Some(Door::Recover),
        ("POST", "/resend") => Some(Door::Resend),
        ("PUT", "/user") => Some(Door::User),
        ("POST", "/token") => Some(Door::Token),
        ("GET" | "POST", "/verify") => Some(Door::Verify),
        ("POST", "/sso") => Some(Door::Sso),
        ("POST", path) if matches!(super::sso::door(path), Some((_, "acs"))) => Some(Door::Assertion),
        ("POST", "/passkeys/authentication/options") => Some(Door::Passkey),
        ("POST", path) => factor(path),
        _ => None,
    }
}

/// Whether a sign-up names neither an email nor a phone.
fn is_of_a_guest(body: &[u8]) -> bool {
    let named = |body: &serde_json::Value, name: &str| body[name].as_str().is_some_and(|text| !text.is_empty());
    serde_json::from_slice(body).is_ok_and(|body| !named(&body, "email") && !named(&body, "phone"))
}

/// Whether an address is of this machine, or of a private network it is in.
fn is_near(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => address.is_loopback() || address.is_private() || address.is_link_local(),
        // `fc00::/7` (unique local addresses) and `fe80::/10` (link local).
        IpAddr::V6(address) => {
            address.is_loopback()
                || (address.segments()[0] & 0xfe00) == 0xfc00
                || (address.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

/// Counts a request at its door.
///
/// # Errors
///
/// `over_request_rate_limit` when its address came too often.
pub(super) fn attempt(settings: &Settings, asked: &Asked, caller: Option<&Caller>, path: &str, now: i64) -> Result<()> {
    let limits = &settings.limits;
    let Some(door) = limits.on.then(|| door_of(asked, path)).flatten() else { return Ok(()) };
    let of_the_project = caller.is_some_and(|caller| caller.key == KeyKind::Secret);
    let named = asked
        .header("sb-forwarded-for")
        .filter(|_| of_the_project)
        .and_then(|listed| listed.split(',').next().and_then(|address| address.trim().parse::<IpAddr>().ok()));
    let address = named.unwrap_or(asked.remote).to_canonical();
    if (is_near(address) && named.is_none()) || limits.takes(door, address, now) {
        return Ok(());
    }
    tracing::warn!(%address, ?door, "Auth refused a request : its address came too often ([auth.rate_limit])");
    Err(AuthError::new(429, "over_request_rate_limit", "Request rate limit reached"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> Limits {
        Limits { on: true, guests: 3.0, sign_ups: 30.0, tokens: 150.0, verifications: 30.0, left: Mutex::default() }
    }

    #[test]
    fn a_door_takes_thirty_at_once_and_then_as_many_as_come_back() {
        let (limits, one, other) = (limits(), IpAddr::from([192, 0, 2, 1]), IpAddr::from([192, 0, 2, 2]));
        assert!((0..30).all(|_| limits.takes(Door::SignUp, one, 1000)));
        assert!(!limits.takes(Door::SignUp, one, 1000));
        assert!(limits.takes(Door::SignUp, other, 1000), "another address counts for itself");
        assert!(limits.takes(Door::Otp, one, 1000), "another door counts for itself");
        assert!(!limits.takes(Door::SignUp, one, 1009), "one comes back in ten seconds");
        assert!(limits.takes(Door::SignUp, one, 1010));
        assert!(!limits.takes(Door::SignUp, one, 1010));
        // Guests : as many at once as in an hour.
        assert!((0..3).all(|_| limits.takes(Door::Guest, one, 1000)));
        assert!(!limits.takes(Door::Guest, one, 1000));
    }

    #[test]
    fn every_door_is_known() {
        let asked = |method: &str, body: &str| Asked {
            method: method.to_owned(),
            path: String::new(),
            query: String::new(),
            headers: Vec::new(),
            body: bytes::Bytes::copy_from_slice(body.as_bytes()),
            remote: IpAddr::from([192, 0, 2, 1]),
        };
        assert_eq!(door_of(&asked("POST", "{}"), "/signup"), Some(Door::Guest));
        assert_eq!(door_of(&asked("POST", r#"{"email":"a@b.co"}"#), "/signup"), Some(Door::SignUp));
        assert_eq!(door_of(&asked("POST", "{}"), "/factors/x/verify"), Some(Door::Factor));
        assert_eq!(door_of(&asked("POST", "{}"), "/factors/recovery-codes/verify"), Some(Door::Factor));
        assert_eq!(door_of(&asked("POST", "{}"), "/factors/x/challenge"), Some(Door::Challenge));
        assert_eq!(door_of(&asked("GET", ""), "/verify"), Some(Door::Verify));
        assert_eq!(door_of(&asked("GET", ""), "/user"), None);
        assert_eq!(door_of(&asked("POST", "{}"), "/factors"), None);
    }
}
