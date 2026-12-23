//! A way to the Redis of the tests. It can be shut and opened again, as when Redis is away for a while, Redis can be another
//! one behind it (started again, or as it was some time ago), and it counts how often somebody goes through it.
//!
//! What a server asks about all of Redis is asked about one account only : the tests beside this one notice nothing.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use am_settings::RedisNode;
use parking_lot::Mutex;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

use super::{CHANGES, RedisSettings};

/// How much is read at once.
const ONE_READ: usize = 64 * 1024;
/// What Redis says before the name of its run (`INFO server`).
const SAYS_ITS_RUN: &[u8] = b"\r\nrun_id:";

/// The way there.
pub(crate) struct Gate {
    port: u16,
    is_open: watch::Sender<bool>,
    behind: Arc<Behind>,
}

/// What is behind the gate, and what went through it.
struct Behind {
    /// The Redis of the tests (`host:port`).
    redis: String,
    /// What is written over in what is asked of Redis : a whole argument of a command, or something as long.
    asked_so: Vec<(Vec<u8>, Vec<u8>)>,
    /// The name of the run of this Redis (`run_id`), of 40 digits.
    run: Mutex<String>,
    /// Redis takes no write but the ones which free memory : its own is full.
    is_full: AtomicBool,
    /// It knows no script by its number : it was started again, or forgot them.
    forgot_scripts: AtomicBool,
    /// It has no command which runs a script by its number.
    takes_texts: AtomicBool,
    /// The connection which asks this next breaks instead.
    breaks_at: Mutex<Option<&'static str>>,
    /// Who asks this waits for an answer which never comes.
    says_nothing_to: Mutex<Option<&'static str>>,
    /// The commands of each trip : what is sent together, before the answer is waited for.
    trips: Mutex<Vec<Vec<String>>>,
}

/// An argument of a command, as it is sent.
fn argument(text: &str) -> Vec<u8> {
    format!("${}\r\n{text}\r\n", text.len()).into_bytes()
}

fn replaced(mut text: Vec<u8>, from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut done = 0;
    while let Some(at) = text[done..].windows(from.len()).position(|part| part == from).map(|at| at + done) {
        text.splice(at..at + from.len(), to.iter().copied());
        done = at + to.len();
    }
    text
}

/// The commands in what is asked, by their names, and where the last whole one ends.
pub(super) fn commands_in(asked: &[u8]) -> (Vec<String>, usize) {
    /// The number a line says after its first letter, and what comes after the line.
    fn number(rest: &[u8], begins: u8) -> Option<(usize, &[u8])> {
        let end = rest.windows(2).position(|two| two == b"\r\n")?;
        let said = rest[..end].strip_prefix(&[begins])?;
        Some((std::str::from_utf8(said).ok()?.parse().ok()?, &rest[end + 2..]))
    }
    let (mut commands, mut whole) = (Vec::new(), 0);
    // (`*2`, then `$3`, `GET`, `$1`, `a` : how many arguments, and each with its length. The first one is the name.)
    'commands: while let Some((arguments, mut rest)) = number(&asked[whole..], b'*') {
        let mut name = None;
        for _ in 0..arguments {
            let Some((length, text)) = number(rest, b'$') else { break 'commands };
            let Some(argument) = text.get(..length) else { break 'commands };
            let Some(after) = text.get(length + 2..) else { break 'commands };
            name.get_or_insert_with(|| String::from_utf8_lossy(argument).to_uppercase());
            rest = after;
        }
        commands.extend(name);
        whole = asked.len() - rest.len();
    }
    (commands, whole)
}

impl Gate {
    /// An open way to the Redis at `redis` (`host:port`), for what is kept of an account (`AM:temp:user:<id>`).
    pub(crate) async fn to(redis: &str, account: &str) -> Self {
        Self::to_one_which_calls(redis, account, account).await
    }

    /// [`Self::to`], where what is kept of the account is kept under another name as long as its own : it is a Redis of its
    /// own, for whoever goes this way.
    pub(crate) async fn to_one_which_calls(redis: &str, account: &str, so: &str) -> Self {
        assert_eq!(account.len(), so.len(), "names of one length");
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a free port binds");
        let port = listener.local_addr().expect("bound address").port();
        let all_counters = format!("AM:temp:user:*{CHANGES}");
        let everything = "AM:temp:user*";
        let behind = Arc::new(Behind {
            redis: redis.to_owned(),
            asked_so: vec![
                (argument(&all_counters), argument(&format!("{account}*{CHANGES}"))),
                (argument(everything), argument(&format!("{account}*"))),
                (account.into(), so.into()),
            ],
            run: Mutex::new("1".repeat(40)),
            is_full: AtomicBool::new(false),
            forgot_scripts: AtomicBool::new(false),
            takes_texts: AtomicBool::new(false),
            breaks_at: Mutex::default(),
            says_nothing_to: Mutex::default(),
            trips: Mutex::default(),
        });
        let (is_open, open) = watch::channel(true);
        let there = Arc::clone(&behind);
        tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                if *open.borrow() {
                    tokio::spawn(Arc::clone(&there).pass(client, open.clone()));
                }
            }
        });
        Self { port, is_open, behind }
    }

    pub(crate) fn settings(&self) -> RedisSettings {
        let node = RedisNode { port: self.port, host: "127.0.0.1".to_owned(), pass: String::new() };
        RedisSettings { nodes: vec![node], ..RedisSettings::default() }
    }

    /// The settings as a variable of the environment says them (`am__redisExternal`).
    pub(crate) fn as_a_variable(&self) -> String {
        format!(r#"{{nodes: [{{port: {}, host: "127.0.0.1", pass: ""}}]}}"#, self.port)
    }

    /// Nobody gets there any more, and who is there is thrown out.
    pub(crate) fn shut(&self) {
        self.is_open.send_replace(false);
    }

    pub(crate) fn open(&self) {
        self.is_open.send_replace(true);
    }

    /// Redis was started again : every connection to it ends, it is another run, and knows no script any more.
    pub(crate) async fn start_again(&self) {
        self.shut();
        let now = uuid::Uuid::new_v4().simple().to_string();
        *self.behind.run.lock() = format!("{now}{}", &now[..8]);
        self.forgot_scripts(true);
        // (For the connections to end.)
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        self.open();
    }

    /// The memory of Redis is full, or not any more.
    pub(crate) fn is_full(&self, is_full: bool) {
        self.behind.is_full.store(is_full, Ordering::Release);
    }

    /// Redis does not know a script by its number, or knows it again.
    pub(crate) fn forgot_scripts(&self, forgot: bool) {
        self.behind.forgot_scripts.store(forgot, Ordering::Release);
    }

    /// Redis has no command which runs a script by its number.
    pub(crate) fn takes_only_texts(&self) {
        self.behind.takes_texts.store(true, Ordering::Release);
    }

    /// The next connection which asks this breaks, and nobody hears what Redis would have said.
    pub(crate) fn breaks_at(&self, command: &'static str) {
        *self.behind.breaks_at.lock() = Some(command);
    }

    /// Redis takes this command from now on and never answers.
    pub(crate) fn says_nothing_to(&self, command: &'static str) {
        *self.behind.says_nothing_to.lock() = Some(command);
    }

    /// The commands of each trip to Redis while something was done.
    pub(crate) async fn trips_of<T>(&self, does: impl Future<Output = T>) -> (Vec<Vec<String>>, T) {
        self.behind.trips.lock().clear();
        let done = does.await;
        (std::mem::take(&mut *self.behind.trips.lock()), done)
    }
}

impl Behind {
    /// Passes on what one connection asks and what Redis says, until the way is shut.
    async fn pass(self: Arc<Self>, client: TcpStream, mut open: watch::Receiver<bool>) {
        let (mut asked, mut answered) = client.into_split();
        let (mut said, mut told) = TcpStream::connect(&self.redis).await.expect("Redis").into_split();
        // (Whoever asks after an answer goes there once more.)
        let is_answered = AtomicBool::new(true);
        let there = async {
            let mut read = Vec::with_capacity(ONE_READ);
            while asked.read_buf(&mut read).await.is_ok_and(|bytes| bytes > 0) {
                let (commands, whole) = commands_in(&read);
                if whole == 0 {
                    continue;
                }
                if self
                    .breaks_at
                    .lock()
                    .take_if(|breaks_at| commands.iter().any(|command| command == breaks_at))
                    .is_some()
                {
                    break;
                }
                let sent: Vec<u8> = read.drain(..whole).collect();
                let silent = *self.says_nothing_to.lock();
                if silent.is_some_and(|silent| commands.iter().any(|command| command == silent)) {
                    continue;
                }
                let mut sent = self.asked_so.iter().fold(sent, |sent, (from, to)| replaced(sent, from, to));
                let is_full = self.is_full.load(Ordering::Acquire);
                if is_full || self.forgot_scripts.load(Ordering::Acquire) {
                    // (No number is so long. The script is sent whole then.)
                    sent = replaced(sent, b"\r\nEVALSHA\r\n$40\r\n", b"\r\nEVALSHA\r\n$41\r\n0");
                }
                if is_full {
                    // (No command of a script has these names : it fails, as one does which takes memory.)
                    sent = replaced(replaced(sent, b"call('HSET'", b"call('HXXX'"), b"call('SET'", b"call('XXX'");
                    // (Nor has one which is sent by itself : what is to be done in one step with it is not done then.)
                    sent = replaced(sent, b"\r\n$3\r\nSET\r\n", b"\r\n$3\r\nXXX\r\n");
                }
                if self.takes_texts.load(Ordering::Acquire) {
                    sent = replaced(sent, b"$7\r\nEVALSHA\r\n", b"$7\r\nEVALXXX\r\n");
                }
                read.reserve(ONE_READ);
                {
                    let mut trips = self.trips.lock();
                    if is_answered.swap(false, Ordering::AcqRel) || trips.is_empty() {
                        trips.push(Vec::new());
                    }
                    if let Some(trip) = trips.last_mut() {
                        trip.extend(commands);
                    }
                }
                if told.write_all(&sent).await.is_err() {
                    break;
                }
            }
        };
        let back = async {
            let mut read = Vec::with_capacity(ONE_READ);
            while said.read_buf(&mut read).await.is_ok_and(|bytes| bytes > 0) {
                if let Some(at) = read.windows(SAYS_ITS_RUN.len()).position(|part| part == SAYS_ITS_RUN) {
                    let (from, run) = (at + SAYS_ITS_RUN.len(), self.run.lock().clone());
                    if read.len() < from + run.len() {
                        continue;
                    }
                    read[from..from + run.len()].copy_from_slice(run.as_bytes());
                }
                is_answered.store(true, Ordering::Release);
                if answered.write_all(&read).await.is_err() {
                    break;
                }
                read.clear();
            }
        };
        tokio::select! {
            () = there => {}
            () = back => {}
            _ = open.wait_for(|is_open| !is_open) => {}
        }
    }
}
