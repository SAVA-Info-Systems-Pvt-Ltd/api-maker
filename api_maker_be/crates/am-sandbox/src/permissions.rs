//! What code on Deno may do : Deno's own permissions, as an account sets them in its Sandbox Settings.
//!
//! Deno is the one runtime which asks before its code reaches out of itself : the network, files, the environment,
//! other programs, native libraries. Each [`Kind`] is allowed whole, for a list (`api.stripe.com`, `/data`), or not at
//! all ([`Allowed`]). What an account does not say stays as it is where the code runs :
//!
//! - its custom code may do everything inside its sandbox, as on Node.js and Bun ([`Permissions::of_code`]) ;
//! - the Edge Functions of a Supabase project may do what they may on Supabase : the network, their own files, `/tmp`,
//!   no other program ([`Permissions::of_functions`]).
//!
//! What runs the code (the runner, its agent) needs a few files whatever an account says : [`Needs`]. They are added to
//! a list, never to « everything », and never shown as something the account allowed.

use std::collections::BTreeMap;

/// What Deno asks a permission for, under Deno's own names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// The network : hosts, with a port or without.
    Net,
    /// Files which are read : files and folders.
    Read,
    /// Files which are written : files and folders.
    Write,
    /// The variables of the environment : their names (`AWS_*`).
    Env,
    /// Other programs : their names or paths.
    Run,
    /// Native libraries : files and folders.
    Ffi,
    /// What the machine says of itself : the names of the functions (`hostname`).
    Sys,
    /// The hosts code is imported from by its address (`https://…`).
    Import,
}

impl Kind {
    /// Every kind, in the order the admin panel lists them.
    pub const ALL: [Self; 8] =
        [Self::Net, Self::Read, Self::Write, Self::Env, Self::Run, Self::Ffi, Self::Sys, Self::Import];

    /// The name Deno has for it (`--allow-net`), which the settings use too.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Net => "net",
            Self::Read => "read",
            Self::Write => "write",
            Self::Env => "env",
            Self::Run => "run",
            Self::Ffi => "ffi",
            Self::Sys => "sys",
            Self::Import => "import",
        }
    }

    /// What a person calls it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Net => "Network",
            Self::Read => "Read files",
            Self::Write => "Write files",
            Self::Env => "Environment variables",
            Self::Run => "Run other programs",
            Self::Ffi => "Native libraries",
            Self::Sys => "Details of the machine",
            Self::Import => "Import code by its address",
        }
    }

    /// What a list of it holds, as an example.
    #[must_use]
    pub fn example(self) -> &'static str {
        match self {
            Self::Net => "api.stripe.com, 10.0.0.5:8080",
            Self::Read => "/opt/am/work/uploads",
            Self::Write => "/tmp",
            Self::Env => "STRIPE_KEY, AWS_*",
            Self::Run => "ffmpeg",
            Self::Ffi => "/usr/lib/libvips.so",
            Self::Sys => "hostname, cpus",
            Self::Import => "esm.sh, deno.land",
        }
    }

    /// The kind of a name.
    #[must_use]
    pub fn of_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

/// How much of a kind is allowed.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Allowed {
    /// All of it.
    Everything,
    /// What is in the list, and nothing else.
    Only(Vec<String>),
    /// Nothing.
    Nothing,
}

impl Allowed {
    /// Whether two say the same : a list holds the same entries in whatever order.
    #[must_use]
    pub fn is_same(&self, other: &Self) -> bool {
        let sorted = |listed: &Vec<String>| {
            let mut listed = listed.clone();
            listed.sort();
            listed.dedup();
            listed
        };
        match (self, other) {
            (Self::Only(mine), Self::Only(theirs)) => sorted(mine) == sorted(theirs),
            _ => self == other,
        }
    }
}

/// A host which is none (RFC 2606) : a list with it alone allows nothing.
const NOWHERE: &str = "nowhere.invalid";

/// The longest entry of a list, and the most entries of one.
const MOST_OF_AN_ENTRY: usize = 300;
const MOST_ENTRIES: usize = 200;

/// The permissions an account names : the kinds it says nothing of are the ones of where its code runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Permissions(BTreeMap<Kind, Allowed>);

/// What runs the code needs for itself, whatever the account allows : added to the lists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Needs {
    /// Files and folders it reads.
    pub read: Vec<String>,
    /// Files and folders it writes.
    pub write: Vec<String>,
    /// Variables it reads.
    pub env: Vec<String>,
    /// Libraries it loads.
    pub ffi: Vec<String>,
    /// Hosts it reaches.
    pub net: Vec<String>,
    /// Hosts it imports code from.
    pub import: Vec<String>,
}

impl Needs {
    fn of(&self, kind: Kind) -> &[String] {
        match kind {
            Kind::Net => &self.net,
            Kind::Read => &self.read,
            Kind::Write => &self.write,
            Kind::Env => &self.env,
            Kind::Ffi => &self.ffi,
            Kind::Import => &self.import,
            Kind::Run | Kind::Sys => &[],
        }
    }
}

impl Permissions {
    /// What custom code on Deno may do when its account says nothing : everything, inside its sandbox.
    #[must_use]
    pub fn of_code() -> Self {
        Self(Kind::ALL.into_iter().map(|kind| (kind, Allowed::Everything)).collect())
    }

    /// What an Edge Function may do when its account says nothing, as on Supabase : the network, the variables it was
    /// given, code by its address ; of the files only what it needs, no other program and no native library.
    #[must_use]
    pub fn of_functions() -> Self {
        let of = |kind| match kind {
            Kind::Net | Kind::Env | Kind::Sys | Kind::Import => Allowed::Everything,
            Kind::Read | Kind::Write | Kind::Run | Kind::Ffi => Allowed::Nothing,
        };
        Self(Kind::ALL.into_iter().map(|kind| (kind, of(kind))).collect())
    }

    /// Whether nothing is said of any kind.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// What is said of a kind.
    #[must_use]
    pub fn get(&self, kind: Kind) -> Option<&Allowed> {
        self.0.get(&kind)
    }

    /// Says how much of a kind is allowed.
    pub fn set(&mut self, kind: Kind, allowed: Allowed) {
        self.0.insert(kind, allowed);
    }

    /// These permissions, with what `others` say of the kinds they say nothing of.
    #[must_use]
    pub fn or(&self, others: &Self) -> Self {
        let mut all = others.0.clone();
        all.extend(self.0.iter().map(|(kind, allowed)| (*kind, allowed.clone())));
        Self(all)
    }

    /// Whether every kind is allowed whole.
    #[must_use]
    pub fn is_everything(&self) -> bool {
        Kind::ALL.iter().all(|kind| self.get(*kind) == Some(&Allowed::Everything))
    }

    /// The options of Deno for these permissions. A kind nothing is said of is not allowed. `needs` : what runs the
    /// code needs for itself. Deno never asks a person (`--no-prompt`).
    #[must_use]
    pub fn options(&self, needs: &Needs) -> Vec<String> {
        let mut options = vec!["--no-prompt".to_owned()];
        if self.is_everything() {
            options.insert(0, "--allow-all".to_owned());
            return options;
        }
        for kind in Kind::ALL {
            let name = kind.name();
            let mut listed = match self.get(kind) {
                Some(Allowed::Everything) => {
                    options.push(format!("--allow-{name}"));
                    continue;
                }
                Some(Allowed::Only(listed)) => listed.clone(),
                Some(Allowed::Nothing) | None => Vec::new(),
            };
            listed.extend(needs.of(kind).iter().cloned());
            // A path with a comma in it can not be named so : it is left out.
            listed.retain(|entry| !entry.is_empty() && !entry.contains(','));
            listed.sort();
            listed.dedup();
            // Without a list Deno imports from the hosts it knows (deno.land, jsr.io, esm.sh), and `--deny-import` holds
            // none of them back (seen with Deno 2.9.9) : a list of nothing does.
            if kind == Kind::Import && listed.is_empty() {
                listed.push(NOWHERE.to_owned());
            }
            if !listed.is_empty() {
                options.push(format!("--allow-{name}={}", listed.join(",")));
            }
            // A variable which is not allowed is not there, as one which was never set : the packages of npm ask for
            // many they can do without, and an error would stop them.
            if kind == Kind::Env {
                options.push("--ignore-env".to_owned());
            }
        }
        options
    }

    /// A text which tells these permissions from others : empty for none.
    #[must_use]
    pub fn key(&self) -> String {
        let said = |allowed: &Allowed| match allowed {
            Allowed::Everything => "*".to_owned(),
            Allowed::Nothing => "-".to_owned(),
            Allowed::Only(listed) => {
                let mut listed = listed.clone();
                listed.sort();
                listed.dedup();
                listed.join(",")
            }
        };
        self.0.iter().map(|(kind, allowed)| format!("{}={}", kind.name(), said(allowed))).collect::<Vec<_>>().join(";")
    }

    /// Why an entry of the list of a kind can not be one, in the words of a person. `None` for one which can be. (No
    /// shell reads it : it is a part of one argument of Deno, whose entries stand between commas.)
    #[must_use]
    pub fn refuse_entry(kind: Kind, entry: &str) -> Option<String> {
        let what = kind.label();
        if entry.trim().is_empty() {
            return Some(format!("{what} : an entry of the list is empty."));
        }
        if entry.len() > MOST_OF_AN_ENTRY {
            return Some(format!("{what} : an entry of the list is longer than {MOST_OF_AN_ENTRY} letters."));
        }
        if entry.contains(',') || entry.chars().any(char::is_control) {
            return Some(format!("{what} : '{entry}' is no entry : write each one by itself, without a comma."));
        }
        if matches!(kind, Kind::Net | Kind::Import) && (entry.contains('/') && !is_network(entry)) {
            return Some(format!("{what} : '{entry}' is no host : write it without 'https://' and without a path."));
        }
        if entry.contains(char::is_whitespace) && !matches!(kind, Kind::Read | Kind::Write | Kind::Ffi | Kind::Run) {
            return Some(format!("{what} : '{entry}' has a space in it."));
        }
        None
    }

    /// Why a list of a kind can not be one ([`Permissions::refuse_entry`]).
    #[must_use]
    pub fn refuse_list(kind: Kind, listed: &[String]) -> Option<String> {
        if listed.len() > MOST_ENTRIES {
            return Some(format!("{} : the list has more than {MOST_ENTRIES} entries.", kind.label()));
        }
        listed.iter().find_map(|entry| Self::refuse_entry(kind, entry))
    }
}

/// Whether a text is a network of addresses (`10.0.0.0/8`), which Deno takes among its hosts.
fn is_network(text: &str) -> bool {
    text.split_once('/').is_some_and(|(address, bits)| {
        address.trim_matches(['[', ']']).parse::<std::net::IpAddr>().is_ok()
            && bits.parse::<u8>().is_ok_and(|bits| bits <= 128)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn only(entries: &[&str]) -> Allowed {
        Allowed::Only(entries.iter().map(|entry| (*entry).to_owned()).collect())
    }

    #[test]
    fn code_may_do_everything_and_a_function_what_it_may_on_supabase() {
        let needs = Needs { read: vec!["/opt/am/work".to_owned()], write: vec!["/tmp".to_owned()], ..Needs::default() };
        assert_eq!(Permissions::of_code().options(&needs), ["--allow-all", "--no-prompt"]);
        assert_eq!(
            Permissions::of_functions().options(&needs),
            [
                "--no-prompt",
                "--allow-net",
                "--allow-read=/opt/am/work",
                "--allow-write=/tmp",
                "--allow-env",
                "--allow-sys",
                "--allow-import"
            ]
        );
        // Without a word nothing is allowed, but what runs the code needs.
        assert_eq!(
            Permissions::default().options(&Needs::default()),
            ["--no-prompt", "--ignore-env", "--allow-import=nowhere.invalid"]
        );
        let needs = Needs { import: vec!["jsr.io:443".to_owned()], ..Needs::default() };
        assert!(Permissions::default().options(&needs).contains(&"--allow-import=jsr.io:443".to_owned()));
    }

    #[test]
    fn what_an_account_says_wins_and_the_rest_stays_as_it_is() {
        let mut said = Permissions::default();
        said.set(Kind::Net, only(&["api.stripe.com", "10.0.0.5:8080", "api.stripe.com"]));
        said.set(Kind::Run, Allowed::Nothing);
        let all = said.or(&Permissions::of_code());
        assert!(!all.is_everything());
        let needs = Needs { ffi: vec!["/opt/am/runners/deno/agent.node".to_owned()], ..Needs::default() };
        let options = all.options(&needs);
        assert!(options.contains(&"--allow-net=10.0.0.5:8080,api.stripe.com".to_owned()), "{options:?}");
        assert!(options.contains(&"--allow-ffi".to_owned()) && options.contains(&"--allow-read".to_owned()));
        assert!(!options.iter().any(|option| option.starts_with("--allow-run") || option == "--allow-all"));
        // What runs the code needs is added to a list, not to everything.
        let mut no_libraries = said.clone();
        no_libraries.set(Kind::Ffi, Allowed::Nothing);
        let options = no_libraries.or(&Permissions::of_code()).options(&needs);
        assert!(options.contains(&"--allow-ffi=/opt/am/runners/deno/agent.node".to_owned()), "{options:?}");
        // Two accounts which say the same have the same key, in whatever order they said it.
        let mut same = Permissions::default();
        same.set(Kind::Run, Allowed::Nothing);
        same.set(Kind::Net, only(&["10.0.0.5:8080", "api.stripe.com"]));
        assert_eq!(said.key(), same.key());
        assert_eq!(said.key(), "net=10.0.0.5:8080,api.stripe.com;run=-");
        assert!(same.get(Kind::Net).zip(said.get(Kind::Net)).is_some_and(|(mine, theirs)| mine.is_same(theirs)));
        assert!(!Allowed::Nothing.is_same(&Allowed::Everything) && !Allowed::Nothing.is_same(&only(&["a"])));
        assert_eq!(Permissions::default().key(), "");
        assert_ne!(said.key(), no_libraries.key());
        // A variable which is not allowed is not there.
        let mut some_env = Permissions::default();
        some_env.set(Kind::Env, only(&["STRIPE_KEY"]));
        let needs = Needs { env: vec!["AM_*".to_owned()], ..Needs::default() };
        let options = some_env.or(&Permissions::of_code()).options(&needs);
        assert!(options.contains(&"--allow-env=AM_*,STRIPE_KEY".to_owned()), "{options:?}");
        assert!(options.contains(&"--ignore-env".to_owned()));
    }

    #[test]
    fn what_can_be_no_entry_is_refused_in_words() {
        let refused = |kind, entry: &str| Permissions::refuse_entry(kind, entry);
        for (kind, entry) in [
            (Kind::Net, "api.stripe.com"),
            (Kind::Net, "*.supabase.co"),
            (Kind::Net, "[::1]:8080"),
            (Kind::Net, "10.0.0.0/8"),
            (Kind::Read, "/data/my files"),
            (Kind::Env, "AWS_*"),
            (Kind::Run, "/usr/bin/ffmpeg"),
            (Kind::Import, "esm.sh"),
        ] {
            assert_eq!(refused(kind, entry), None, "{entry}");
        }
        assert!(refused(Kind::Net, "https://api.stripe.com/v1").is_some_and(|said| said.contains("is no host")));
        assert!(refused(Kind::Net, "a,b").is_some_and(|said| said.contains("without a comma")));
        assert!(refused(Kind::Env, "A B").is_some_and(|said| said.contains("a space")));
        // A line of its own would be another option of the file which says how the runner starts.
        assert!(refused(Kind::Read, "/a\narg --allow-all").is_some());
        assert!(refused(Kind::Run, "  ").is_some_and(|said| said.contains("is empty")));
        assert!(refused(Kind::Run, &"x".repeat(301)).is_some());
        assert!(Permissions::refuse_list(Kind::Run, &vec!["x".to_owned(); 201]).is_some());
        for kind in Kind::ALL {
            assert_eq!(Kind::of_name(kind.name()), Some(kind));
            let examples: Vec<String> = kind.example().split(", ").map(str::to_owned).collect();
            assert_eq!(Permissions::refuse_list(kind, &examples), None, "{}", kind.name());
        }
        assert_eq!(Kind::of_name("everything"), None);
    }
}
