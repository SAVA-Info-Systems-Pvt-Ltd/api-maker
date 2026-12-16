//! An agent whose core did not start : what it does with the pipe of its runner. The core itself needs API Maker's
//! data, which its backend answers, and Redis : how far it starts with a backend of the test is tested here, the
//! whole of it where a sandbox runs (the tests of `am-sandbox` and of `am-server`).

use std::collections::VecDeque;
use std::io::{Read as _, Write as _};
#[cfg(unix)]
use std::os::fd::AsRawFd as _;
use std::time::Duration;

use parking_lot::Condvar;
use tokio::io::DuplexStream;

use super::*;

/// How long a test waits for what has to arrive.
const PATIENCE: Duration = Duration::from_secs(5);

/// A message the runner of a test was handed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Message {
    kind: Kind,
    id: u64,
    text: Vec<u8>,
}

/// What the runner of a test was handed, kept until the test takes it.
#[derive(Debug, Default)]
struct Inbox {
    /// The messages, and whether the backend is gone.
    waiting: Mutex<(VecDeque<Message>, bool)>,
    arrived: Condvar,
}

impl Inbox {
    fn new() -> Self {
        Self::default()
    }

    fn put(&self, kind: Kind, id: u64, text: Vec<u8>) {
        let mut waiting = self.waiting.lock();
        if !waiting.1 {
            waiting.0.push_back(Message { kind, id, text });
            self.arrived.notify_all();
        }
    }

    /// The next message : waits until there is one. `None` once the backend is gone and nothing waits any more.
    fn next(&self) -> Option<Message> {
        let mut waiting = self.waiting.lock();
        loop {
            if let Some(message) = waiting.0.pop_front() {
                return Some(message);
            }
            if waiting.1 {
                return None;
            }
            self.arrived.wait(&mut waiting);
        }
    }

    fn is_empty(&self) -> bool {
        self.waiting.lock().0.is_empty()
    }

    fn is_gone(&self) -> bool {
        self.waiting.lock().1
    }
}

impl Runner for Inbox {
    fn from_backend(&self, frame: Vec<u8>) {
        self.put(Kind::Backend, 0, frame);
    }

    fn from_agent(&self, message: Vec<u8>) {
        self.put(Kind::Agent, 0, message);
    }

    fn answered(&self, id: u64, answer: Vec<u8>) {
        self.put(Kind::Answer, id, answer);
    }

    fn gone(&self) {
        self.waiting.lock().1 = true;
        self.arrived.notify_all();
    }
}

fn threads() -> &'static tokio::runtime::Runtime {
    runtime().expect("the threads of the agent")
}

fn options() -> Options {
    Options { runtime: "test 1.0".to_owned(), refs: true }
}

/// An agent over a pipe of memory : the agent, the inbox of its runner, and the ends the backend holds.
fn agent_of() -> (Arc<Agent>, Arc<Inbox>, DuplexStream, DuplexStream) {
    let (to_agent, input) = tokio::io::duplex(64 * 1024);
    let (output, from_agent) = tokio::io::duplex(64 * 1024);
    let inbox = Arc::new(Inbox::new());
    let agent = Agent::over(
        threads().handle(),
        Box::new(input),
        Box::new(output),
        options(),
        Arc::clone(&inbox) as Arc<dyn Runner>,
    );
    (agent, inbox, to_agent, from_agent)
}

fn send(to_agent: &mut DuplexStream, message: &[u8]) {
    threads().block_on(async {
        to_agent.write_all(&framed(message)).await.expect("written");
        to_agent.flush().await.expect("flushed");
    });
}

/// The next frame the agent wrote to its backend.
fn frame_of(from_agent: &mut DuplexStream) -> Vec<u8> {
    threads()
        .block_on(async { tokio::time::timeout(PATIENCE, read_bytes(from_agent)).await })
        .expect("a frame in time")
        .expect("the agent still writes")
}

/// The next message of the inbox, which has to arrive in time.
fn message_of(inbox: &Arc<Inbox>) -> Option<Message> {
    let (told, heard) = std::sync::mpsc::channel();
    let waiting = Arc::clone(inbox);
    std::thread::spawn(move || {
        let _ = told.send(waiting.next());
    });
    heard.recv_timeout(PATIENCE).expect("a message in time")
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).expect("text")
}

#[test]
fn the_name_of_the_build_is_the_one_of_the_sources() {
    assert_eq!(build(), am_build::BUILD);
    assert_eq!(build().len(), 16);
    // The threads are made once.
    assert!(std::ptr::eq(threads(), threads()));
}

#[test]
fn a_runner_whose_core_did_not_start_gets_the_frames_of_its_backend() {
    let (agent, inbox, mut to_agent, _from_agent) = agent_of();
    assert!(!agent.is_started());
    for frame in [
        &br#"{"t":"hello","v":1}"#[..],
        br#"{"t":"run","id":4,"admin":"a","codes":[],"req":{},"res":{}}"#,
        br#"{"t":"result","id":2,"ok":true,"value":null,"logs":[]}"#,
        br#"{"t":"evict","admin":"a"}"#,
    ] {
        send(&mut to_agent, frame);
        let message = message_of(&inbox).expect("a message");
        assert_eq!((message.kind, message.id, text(&message.text)), (Kind::Backend, 0, text(frame)));
    }
    // What only a started core reads is the runner's, as long as there is none.
    for frame in [&br#"{"t":"changed","collection":"am_users"}"#[..], br#"{"t":"settle","id":3}"#] {
        send(&mut to_agent, frame);
        assert_eq!(text(&message_of(&inbox).expect("a message").text), text(frame));
    }
}

#[test]
fn what_a_runner_says_goes_to_its_backend_in_the_order_it_was_said() {
    let (agent, _inbox, _to_agent, mut from_agent) = agent_of();
    agent.say(false, br#"{"t":"hello","v":1,"runtime":"test 1.0"}"#.to_vec());
    for number in 0..200 {
        agent.say(false, format!(r#"{{"t":"done","id":{number},"req":{{}},"res":{{}}}}"#).into_bytes());
    }
    assert_eq!(text(&frame_of(&mut from_agent)), r#"{"t":"hello","v":1,"runtime":"test 1.0"}"#);
    for number in 0..200 {
        assert_eq!(text(&frame_of(&mut from_agent)), format!(r#"{{"t":"done","id":{number},"req":{{}},"res":{{}}}}"#));
    }
    // Nothing of this process hears what is said to a core which is not there.
    agent.say(true, br#"{"t":"done","id":1}"#.to_vec());
    agent.say(false, b"{}".to_vec());
    assert_eq!(text(&frame_of(&mut from_agent)), "{}");
}

#[test]
fn what_the_code_prints_before_the_core_started_is_for_the_backend() {
    let (agent, _inbox, _to_agent, mut from_agent) = agent_of();
    agent.print("one \"two\"\nthree\u{e9}");
    agent.print("");
    agent.print("x");
    assert_eq!(text(&frame_of(&mut from_agent)), "{\"t\":\"out\",\"text\":\"one \\\"two\\\"\\nthree\u{e9}\"}");
    assert_eq!(text(&frame_of(&mut from_agent)), r#"{"t":"out","text":"x"}"#);
}

#[test]
fn a_call_before_the_core_started_is_answered_by_nobody() {
    let (agent, inbox, _to_agent, _from_agent) = agent_of();
    assert!(!agent.call(true, 1, "db.getAll".to_owned(), "[]".to_owned(), 7));
    assert!(inbox.is_empty());
}

#[test]
fn a_brief_which_can_not_be_read_leaves_the_runner_as_it_was() {
    let (agent, inbox, mut to_agent, mut from_agent) = agent_of();
    send(&mut to_agent, br#"{"t":"agent","brief":"#);
    let said = frame_of(&mut from_agent);
    assert!(
        text(&said).starts_with(r#"{"t":"agent","ok":false,"message":"the brief of the agent is no JSON"#),
        "{}",
        text(&said)
    );
    assert!(!agent.is_started());
    // The frame was the agent's : the runner never sees it. What follows is passed on as before.
    send(&mut to_agent, br#"{"t":"hello","v":1}"#);
    assert_eq!(text(&message_of(&inbox).expect("a message").text), r#"{"t":"hello","v":1}"#);
    agent.say(false, br#"{"t":"hello","v":1,"runtime":"test 1.0"}"#.to_vec());
    assert_eq!(text(&frame_of(&mut from_agent)), r#"{"t":"hello","v":1,"runtime":"test 1.0"}"#);
}

#[test]
fn a_brief_which_is_no_text_is_refused_in_words() {
    let (_agent, _inbox, mut to_agent, mut from_agent) = agent_of();
    let mut frame = br#"{"t":"agent","brief":""#.to_vec();
    frame.extend_from_slice(&[0xff, 0xfe]);
    send(&mut to_agent, &frame);
    assert_eq!(
        text(&frame_of(&mut from_agent)),
        r#"{"t":"agent","ok":false,"message":"the brief of the agent is no text"}"#
    );
}

/// The frame which starts the core of an agent of a runner of this machine : settings with what they must name, API
/// Maker's data at its server (the backend of the test), a Redis on a port where nothing listens.
const BRIEF: &[u8] = br#"{"t":"agent","brief":{"am":{"port":38246,"BE_HOST_PORT":"http://127.0.0.1:38246","dataStore":"agent:server","passCommunication":"c","passJWT":"j","passDBEncryptDecrypt":"d","redisInternal":{"nodes":[{"host":"127.0.0.1","port":1,"pass":""}]},"sandbox":{"imageName":{"sandboxNode":"node"}},"jwtOptions":{"expiresIn":3600},"uploadedFileRemoveOlderThanThisTimeInSeconds":600},"accessToken":"t","server":{"id":"s1"}},"sandbox":{"account":"","native":true}}"#;

/// What a core asks of its backend first as it starts : whether its backend answers API Maker's data. The number of
/// the ask.
fn ping_of(from_agent: &mut DuplexStream) -> u64 {
    let frame = frame_of(from_agent);
    let (kind, id) = head(&frame).unwrap_or_else(|| panic!("a call : {}", text(&frame)));
    assert_eq!(kind, "call", "{}", text(&frame));
    assert!(id >= FIRST_ASK, "{}", text(&frame));
    assert!(text(&frame).contains(r#""api":"agent.store""#), "{}", text(&frame));
    assert!(text(&frame).contains(r#""op":"ping""#), "{}", text(&frame));
    id
}

#[test]
fn what_the_core_asks_as_it_starts_is_answered_and_the_frames_behind_it_wait_for_it() {
    let (agent, inbox, mut to_agent, mut from_agent) = agent_of();
    send(&mut to_agent, BRIEF);
    let ping = ping_of(&mut from_agent);
    // A frame of the backend while the core starts : it waits for the core.
    send(&mut to_agent, br#"{"t":"hello","v":1}"#);
    std::thread::sleep(Duration::from_millis(300));
    assert!(inbox.is_empty(), "the frame waits for the core");
    // The answer of the ask reaches the core, which is not there yet : it reads it, and says why it did not start.
    let answer = format!(
        r#"{{"t":"result","id":{ping},"ok":false,"errors":[{{"code":500,"message":"no store here"}}],"logs":[]}}"#
    );
    send(&mut to_agent, answer.as_bytes());
    let said = frame_of(&mut from_agent);
    assert!(
        text(&said).starts_with(
            r#"{"t":"agent","ok":false,"message":"unable to reach the data of API Maker from the sandbox : "#
        ),
        "{}",
        text(&said)
    );
    assert!(text(&said).contains("no store here"), "{}", text(&said));
    assert!(!agent.is_started());
    // The frame which waited is the runner's now, before the ones which follow.
    assert_eq!(text(&message_of(&inbox).expect("a message").text), r#"{"t":"hello","v":1}"#);
    send(&mut to_agent, br#"{"t":"evict","admin":"a"}"#);
    assert_eq!(text(&message_of(&inbox).expect("a message").text), r#"{"t":"evict","admin":"a"}"#);
}

#[test]
fn a_core_whose_backend_answers_goes_on_with_its_start() {
    let (agent, _inbox, mut to_agent, mut from_agent) = agent_of();
    send(&mut to_agent, BRIEF);
    let ping = ping_of(&mut from_agent);
    let answer = format!(r#"{{"t":"result","id":{ping},"ok":true,"value":{{"reply":"unit"}},"logs":[]}}"#);
    send(&mut to_agent, answer.as_bytes());
    // What it reads next of API Maker's data (the settings of the root user) is answered too : there is nothing.
    let mut read = 0;
    let said = loop {
        let frame = frame_of(&mut from_agent);
        if frame.starts_with(br#"{"t":"agent""#) {
            break frame;
        }
        let Some(("call", id)) = head(&frame) else { panic!("a call : {}", text(&frame)) };
        assert!(text(&frame).contains(r#""api":"agent.store""#), "{}", text(&frame));
        let nothing =
            format!(r#"{{"t":"result","id":{id},"ok":true,"value":{{"reply":"documents","documents":[]}},"logs":[]}}"#);
        send(&mut to_agent, nothing.as_bytes());
        read += 1;
    };
    assert_eq!(text(&said), r#"{"t":"agent","ok":true}"#);
    assert!(read > 0, "the core read API Maker's data as it started");
    assert!(agent.is_started());
}

#[test]
fn what_the_core_asked_of_a_backend_which_is_gone_hears_so() {
    let (_agent, _inbox, mut to_agent, mut from_agent) = agent_of();
    send(&mut to_agent, BRIEF);
    let _ping = ping_of(&mut from_agent);
    // The backend writes no more : the ask is answered with that, and the core says it did not start.
    drop(to_agent);
    let said = frame_of(&mut from_agent);
    assert!(text(&said).starts_with(r#"{"t":"agent","ok":false,"message":"#), "{}", text(&said));
    assert!(text(&said).contains("The server of the sandbox is gone."), "{}", text(&said));
}

#[test]
fn the_runner_is_told_when_its_backend_is_gone() {
    let (_agent, inbox, mut to_agent, _from_agent) = agent_of();
    send(&mut to_agent, br#"{"t":"hello","v":1}"#);
    drop(to_agent);
    // What arrived before the end is still read.
    assert_eq!(message_of(&inbox).map(|message| message.kind), Some(Kind::Backend));
    assert_eq!(message_of(&inbox), None);
    assert!(inbox.is_gone());
}

/// A runner which panics when it is handed a frame of its backend which says `boom`, and says when it is told that its
/// backend is gone.
struct Brittle {
    gone: std::sync::mpsc::Sender<()>,
}

impl Runner for Brittle {
    fn from_backend(&self, frame: Vec<u8>) {
        assert!(!frame.windows(4).any(|word| word == b"boom"), "a frame nothing foresaw, on purpose");
    }

    fn from_agent(&self, _message: Vec<u8>) {}

    fn answered(&self, _id: u64, _answer: Vec<u8>) {}

    fn gone(&self) {
        let _ = self.gone.send(());
    }
}

#[test]
fn the_runner_is_told_that_its_backend_is_gone_however_the_reading_ends() {
    let (to_agent, input) = tokio::io::duplex(64 * 1024);
    let (output, _from_agent) = tokio::io::duplex(64 * 1024);
    let (told, heard) = std::sync::mpsc::channel();
    let _agent =
        Agent::over(threads().handle(), Box::new(input), Box::new(output), options(), Arc::new(Brittle { gone: told }));
    let mut to_agent = to_agent;
    send(&mut to_agent, br#"{"t":"hello","v":1}"#);
    assert!(heard.recv_timeout(Duration::from_millis(200)).is_err(), "the backend is there");
    // What reads a frame panics : nothing is read any more, and the runner is told, where it lived on for ever.
    send(&mut to_agent, br#"{"t":"boom"}"#);
    assert_eq!(heard.recv_timeout(PATIENCE), Ok(()), "told that nothing arrives any more");
}

/// What `the_log_of_an_agent_whose_error_output_is_gone_goes_nowhere_and_the_agent_goes_on` runs in a process of its
/// own : the log of the agent, to an error output nobody reads any more.
const LOG_PROBE: &str = "AM_TEST_AGENT_LOG_PROBE";

#[cfg(unix)]
#[test]
fn the_log_of_an_agent_whose_error_output_is_gone_goes_nowhere_and_the_agent_goes_on() {
    if std::env::var_os(LOG_PROBE).is_some() {
        // In the process of the probe : its error output is a pipe whose reader is gone, as the one of a runner of the
        // machine of the server is once its server is. Each line fails to be written.
        super::log();
        tracing::info!("the backend is gone : the runner ends");
        tracing::warn!("and once more");
        return;
    }
    let program = std::env::current_exe().expect("the program of the tests");
    let mut probe = std::process::Command::new(program)
        .args(["--exact", "tests::the_log_of_an_agent_whose_error_output_is_gone_goes_nowhere_and_the_agent_goes_on"])
        // The output of the tests themselves is not taken : what the log writes goes to the error output as it is.
        .args(["--nocapture", "--test-threads=1"])
        .env(LOG_PROBE, "1")
        .env("AM_LOG", "info")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("the probe starts");
    // Nobody reads its error output : a write to it fails (`EPIPE`).
    drop(probe.stderr.take());
    let mut said = String::new();
    probe.stdout.take().expect("its output").read_to_string(&mut said).expect("what the probe said");
    let ended = probe.wait().expect("the probe ends");
    // Told that a line could not be written, the log said so with `eprintln!` to the same error output, which panics :
    // the probe failed, as the task of an agent which logged ended.
    assert!(ended.success(), "{ended} : {said}");
    assert!(said.contains("1 passed"), "{said}");
}

#[test]
fn the_runner_is_told_when_nothing_reaches_its_backend_any_more() {
    let (agent, inbox, _to_agent, from_agent) = agent_of();
    drop(from_agent);
    agent.say(false, b"{}".to_vec());
    assert_eq!(message_of(&inbox), None);
}

#[test]
fn a_frame_which_is_cut_short_ends_the_pipe() {
    let (_agent, inbox, mut to_agent, _from_agent) = agent_of();
    threads().block_on(async {
        // A frame of ten bytes of which four arrive.
        to_agent.write_all(&[0, 0, 0, 10, b'{', b'"', b't', b'"']).await.expect("written");
    });
    drop(to_agent);
    assert_eq!(message_of(&inbox), None);
}

#[cfg(unix)]
#[test]
fn the_pipes_of_a_process_are_taken_over_by_their_descriptors() {
    let (input, mut to_agent) = std::io::pipe().expect("a pipe");
    let (mut from_agent, output) = std::io::pipe().expect("a pipe");
    let inbox = Arc::new(Inbox::new());
    let agent = Agent::attach(
        threads().handle(),
        input.as_raw_fd(),
        output.as_raw_fd(),
        options(),
        Arc::clone(&inbox) as Arc<dyn Runner>,
    )
    .expect("attached");
    // The agent has copies : what the runner does with its own descriptors changes nothing.
    drop(input);
    drop(output);
    to_agent.write_all(&framed(br#"{"t":"hello","v":1}"#)).expect("written");
    assert_eq!(text(&message_of(&inbox).expect("a message").text), r#"{"t":"hello","v":1}"#);
    agent.say(false, br#"{"t":"hello","v":1,"runtime":"test 1.0","refs":true}"#.to_vec());
    let mut length = [0_u8; 4];
    from_agent.read_exact(&mut length).expect("the length of a frame");
    let mut frame = vec![0_u8; u32::from_be_bytes(length) as usize];
    from_agent.read_exact(&mut frame).expect("a frame");
    assert_eq!(text(&frame), r#"{"t":"hello","v":1,"runtime":"test 1.0","refs":true}"#);
    // The backend closes its end : the runner is told.
    drop(to_agent);
    assert_eq!(message_of(&inbox), None);
}

#[cfg(unix)]
#[test]
fn what_is_neither_a_socket_nor_a_pipe_is_not_taken_over() {
    let file = std::fs::File::open(std::env::current_exe().expect("this program")).expect("a file");
    let inbox = Arc::new(Inbox::new());
    let refused = Agent::attach(
        threads().handle(),
        file.as_raw_fd(),
        file.as_raw_fd(),
        options(),
        Arc::clone(&inbox) as Arc<dyn Runner>,
    );
    assert_eq!(
        refused.err().map(|error| error.to_string()).as_deref(),
        Some("the pipe of the runner is neither a socket nor a pipe")
    );
    // A pipe to read and a file to write : nothing is taken either.
    let (input, _to_agent) = std::io::pipe().expect("a pipe");
    let refused = Agent::attach(
        threads().handle(),
        input.as_raw_fd(),
        file.as_raw_fd(),
        options(),
        Arc::clone(&inbox) as Arc<dyn Runner>,
    );
    assert!(refused.is_err());
    let unnamed = Agent::attach(threads().handle(), -1, 1, options(), inbox as Arc<dyn Runner>);
    assert_eq!(
        unnamed.err().map(|error| error.to_string()).as_deref(),
        Some("the pipe of the runner is named by no descriptor")
    );
}

#[cfg(unix)]
#[test]
fn a_socket_is_both_ways_of_the_pipe() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let mut backend = std::net::TcpStream::connect(listener.local_addr().expect("an address")).expect("connected");
    let (runner, _) = listener.accept().expect("accepted");
    let inbox = Arc::new(Inbox::new());
    // In a sandbox the input and the output of a runner are the socket of its backend.
    let agent = Agent::attach(
        threads().handle(),
        runner.as_raw_fd(),
        runner.as_raw_fd(),
        options(),
        Arc::clone(&inbox) as Arc<dyn Runner>,
    )
    .expect("attached");
    drop(runner);
    backend.write_all(&framed(br#"{"t":"hello","v":1}"#)).expect("written");
    assert_eq!(message_of(&inbox).map(|message| message.kind), Some(Kind::Backend));
    agent.say(false, b"{\"t\":\"hello\"}".to_vec());
    backend.set_read_timeout(Some(PATIENCE)).expect("a timeout");
    let mut frame = [0_u8; 17];
    backend.read_exact(&mut frame).expect("a frame");
    assert_eq!(&frame[..4], &[0, 0, 0, 13]);
    assert_eq!(text(&frame[4..]), "{\"t\":\"hello\"}");
}

#[cfg(unix)]
#[test]
fn two_sockets_are_the_two_ways_of_the_pipe() {
    // What some runtimes start a process with : a socket of the machine for its input, another one for its output.
    let (mut to_agent, input) = std::os::unix::net::UnixStream::pair().expect("a pair of sockets");
    let (output, mut from_agent) = std::os::unix::net::UnixStream::pair().expect("a pair of sockets");
    let inbox = Arc::new(Inbox::new());
    let agent = Agent::attach(
        threads().handle(),
        input.as_raw_fd(),
        output.as_raw_fd(),
        options(),
        Arc::clone(&inbox) as Arc<dyn Runner>,
    )
    .expect("attached");
    to_agent.write_all(&framed(br#"{"t":"hello","v":1}"#)).expect("written");
    assert_eq!(text(&message_of(&inbox).expect("a message").text), r#"{"t":"hello","v":1}"#);
    agent.say(false, b"{}".to_vec());
    from_agent.set_read_timeout(Some(PATIENCE)).expect("a timeout");
    let mut frame = [0_u8; 6];
    from_agent.read_exact(&mut frame).expect("a frame");
    assert_eq!(frame, [0, 0, 0, 2, b'{', b'}']);
    // Nothing was written to the socket the frames are read from.
    to_agent.set_nonblocking(true).expect("no waiting");
    assert!(to_agent.read(&mut frame).is_err());
}

/// The number a runner of Windows names a handle by ([`RawFd`]).
#[cfg(windows)]
fn number_of(handle: &impl std::os::windows::io::AsRawHandle) -> RawFd {
    RawFd::try_from(handle.as_raw_handle() as usize).expect("a handle Windows numbers below 2^31")
}

#[cfg(windows)]
#[test]
fn the_pipes_of_a_process_are_taken_over_by_their_handles() {
    let (input, mut to_agent) = std::io::pipe().expect("a pipe");
    let (mut from_agent, output) = std::io::pipe().expect("a pipe");
    let inbox = Arc::new(Inbox::new());
    let agent = Agent::attach(
        threads().handle(),
        number_of(&input),
        number_of(&output),
        options(),
        Arc::clone(&inbox) as Arc<dyn Runner>,
    )
    .expect("attached");
    // The agent has copies : what the runner does with its own handles changes nothing.
    drop(input);
    drop(output);
    to_agent.write_all(&framed(br#"{"t":"hello","v":1}"#)).expect("written");
    assert_eq!(text(&message_of(&inbox).expect("a message").text), r#"{"t":"hello","v":1}"#);
    agent.say(false, br#"{"t":"hello","v":1,"runtime":"test 1.0","refs":true}"#.to_vec());
    let mut length = [0_u8; 4];
    from_agent.read_exact(&mut length).expect("the length of a frame");
    let mut frame = vec![0_u8; u32::from_be_bytes(length) as usize];
    from_agent.read_exact(&mut frame).expect("a frame");
    assert_eq!(text(&frame), r#"{"t":"hello","v":1,"runtime":"test 1.0","refs":true}"#);
    // The backend closes its end : the runner is told.
    drop(to_agent);
    assert_eq!(message_of(&inbox), None);
}

#[cfg(windows)]
#[test]
fn what_is_no_pipe_of_windows_is_not_taken_over() {
    let file = std::fs::File::open(std::env::current_exe().expect("this program")).expect("a file");
    let inbox = Arc::new(Inbox::new());
    let refused = Agent::attach(
        threads().handle(),
        number_of(&file),
        number_of(&file),
        options(),
        Arc::clone(&inbox) as Arc<dyn Runner>,
    );
    assert_eq!(
        refused.err().map(|error| error.to_string()).as_deref(),
        Some("the pipe of the runner is neither a socket nor a pipe")
    );
    // A pipe to read and a file to write : nothing is taken either.
    let (input, _to_agent) = std::io::pipe().expect("a pipe");
    let refused = Agent::attach(
        threads().handle(),
        number_of(&input),
        number_of(&file),
        options(),
        Arc::clone(&inbox) as Arc<dyn Runner>,
    );
    assert!(refused.is_err());
    let unnamed = Agent::attach(threads().handle(), -1, 1, options(), inbox as Arc<dyn Runner>);
    assert_eq!(
        unnamed.err().map(|error| error.to_string()).as_deref(),
        Some("the pipe of the runner is named by no descriptor")
    );
}

#[test]
fn the_run_a_frame_ends_is_found_however_its_runner_wrote_it() {
    // As the runner of JavaScript writes it : the kind and the id first.
    assert_eq!(crate::run_ended(br#"{"t":"done","id":17,"req":{},"res":{"output":[1,2]},"plain":true}"#), Some(17));
    // Its members sorted by their names.
    assert_eq!(
        crate::run_ended(br#"{"id":17,"plain":true,"req":{},"res":{"output":[{"t":"call","id":3}]},"t":"done"}"#),
        Some(17)
    );
    // What ends no run : a call, what the code printed, an answer for the core, a frame which is cut short.
    for frame in [
        &br#"{"t":"call","id":2,"run":17,"api":"db.getAll","args":[]}"#[..],
        br#"{"api":"db.getAll","args":[],"id":2,"run":17,"t":"call"}"#,
        br#"{"t":"out","text":"{\"t\":\"done\",\"id\":17}"}"#,
        br#"{"t":"told","id":17,"ok":true}"#,
        br#"{"id":17,"plain":true,"t":"done""#,
        br#"{"t":"done"}"#,
        b"",
    ] {
        assert_eq!(crate::run_ended(frame), None, "{}", String::from_utf8_lossy(frame));
    }
}

#[test]
fn what_the_core_asks_of_its_backend_is_a_call_on_the_pipe() {
    let frame = asked_frame(
        FIRST_ASK + 2,
        "agent.run",
        vec![Bson::Document(bson::doc! { "category": "CUSTOM_APIS", "at": bson::DateTime::from_millis(5) })],
        None,
    );
    assert_eq!(
        text(&frame),
        format!(
            r#"{{"t":"call","id":{},"run":0,"api":"agent.run","args":[{{"category":"CUSTOM_APIS","at":{{"$am":"d","v":5}}}}]}}"#,
            FIRST_ASK + 2
        )
    );
    // The backend reads whom the frame is for at its start, as it does for a call of code.
    assert_eq!(head(&frame), Some(("call", FIRST_ASK + 2)));
}

/// The values of the arguments of a frame of a call, as a server reads them (`answer_call` of `am_sandbox`).
fn args_of(frame: &[u8]) -> Bson {
    let Ok(Bson::Document(mut message)) = am_value::json::parse(text(frame)) else { panic!("an object") };
    message.remove("args").map(am_sandbox::value::read).expect("arguments")
}

#[test]
fn a_call_handed_to_the_backend_carries_the_text_its_arguments_came_as() {
    // A list as a runner writes it : spaces and an order of keys of its own, a date and `undefined` tagged, a text with
    // what has to be escaped.
    let written = r#"[ {"z" : 1, "a":[true, null], "at":{"$am":"d","v":5}} , "two \"2\" é",{"$am":"u"} ]"#;
    let of = Bson::Document(bson::doc! { "category": "CUSTOM_APIS", "adminPath": "shop" });
    let head_of = vec![of.clone(), Bson::String("db.getAll".to_owned())];
    let frame = asked_frame(FIRST_ASK + 3, "agent.sys", head_of.clone(), Some(written));
    // The text is in the frame as it came : it was neither read nor written again.
    let said = text(&frame);
    assert!(said.starts_with(r#"{"t":"call","id":1099511627779,"run":0,"api":"agent.sys","args":[{"#), "{said}");
    assert!(said.ends_with(&format!(r#","db.getAll",{written}]}}"#)), "{said}");
    assert_eq!(head(&frame), Some(("call", FIRST_ASK + 3)));
    // The server reads what it reads of the same call sent as values.
    let read = am_value::json::parse(written).map(am_sandbox::value::read).expect("a list");
    let mut as_values = head_of;
    as_values.push(read.clone());
    assert_eq!(args_of(&frame), args_of(&asked_frame(FIRST_ASK + 3, "agent.sys", as_values, None)));
    assert_eq!(
        args_of(&frame),
        Bson::Array(vec![of, Bson::String("db.getAll".to_owned()), read]),
        "the values the core read of the text"
    );
    // A text with nothing before it, and an empty list.
    assert_eq!(
        text(&asked_frame(1, "x", Vec::new(), Some("[]"))),
        r#"{"t":"call","id":1,"run":0,"api":"x","args":[[]]}"#
    );
}

#[test]
fn the_backend_is_handed_the_text_of_the_arguments_as_it_came() {
    let backend = Arc::new(Backend::default());
    let (out, mut waiting) = mpsc::unbounded_channel();
    backend.reaches(out);
    let written = "[1,  {\"b\":2,\"a\":1}]";
    let asking = {
        let backend = Arc::clone(&backend);
        threads().spawn(async move {
            am_core::agent::Backend::ask_written(&*backend, "agent.sys", vec![Bson::String("x".to_owned())], written)
                .await
        })
    };
    let frame = threads()
        .block_on(async { tokio::time::timeout(PATIENCE, waiting.recv()).await })
        .expect("in time")
        .expect("a frame");
    let (kind, id) = head(&frame[4..]).expect("a call");
    assert_eq!(kind, "call");
    assert!(text(&frame[4..]).ends_with(&format!(r#""args":["x",{written}]}}"#)), "{}", text(&frame[4..]));
    backend.answered(id, br#"{"t":"result","ok":true,"value":"done","logs":[]}"#.to_vec());
    let called =
        threads().block_on(async { tokio::time::timeout(PATIENCE, asking).await }).expect("in time").expect("asked");
    assert_eq!(called.outcome, Ok(Bson::String("done".to_owned())));
}

#[test]
fn the_answer_of_the_backend_is_read_as_a_call_gives_it() {
    let given = read_answer(
        br#"{"t":"result","id":1099511627777,"ok":true,"value":{"req":{},"at":{"$am":"d","v":5}},"logs":["a","b"]}"#,
    );
    assert_eq!(given.outcome, Ok(Bson::Document(bson::doc! { "req": {}, "at": bson::DateTime::from_millis(5) })));
    assert_eq!(given.logs, ["a", "b"]);
    let thrown =
        read_answer(br#"{"t":"result","id":1,"ok":false,"errors":[{"code":409,"message":"closed"}],"logs":[]}"#);
    assert_eq!(thrown.outcome, Err(vec![Bson::Document(bson::doc! { "code": 409, "message": "closed" })]));
    // An answer without a value gives none, one which says nothing of what went wrong gives no errors.
    assert_eq!(read_answer(br#"{"t":"result","id":1,"ok":true}"#).outcome, Ok(Bson::Undefined));
    assert_eq!(read_answer(br#"{"t":"result","id":1,"ok":false}"#).outcome, Err(Vec::new()));
    let unread = read_answer(b"not json");
    assert_eq!(
        unread.outcome,
        Err(vec![Bson::Document(
            bson::doc! { "code": 500, "message": "The server of the sandbox answered what can not be read." }
        )])
    );
}

#[test]
fn the_backend_which_is_not_reached_answers_in_words() {
    let backend = Backend::default();
    let called = threads().block_on(am_core::agent::Backend::ask(&backend, "agent.run", Vec::new()));
    assert_eq!(
        called.outcome,
        Err(vec![Bson::Document(bson::doc! { "code": 500, "message": "The agent does not reach its server yet." })])
    );
    // A backend which went away while it was asked.
    let (out, waiting) = mpsc::unbounded_channel();
    backend.reaches(out);
    drop(waiting);
    let called = threads().block_on(am_core::agent::Backend::ask(&backend, "agent.run", Vec::new()));
    assert_eq!(
        called.outcome,
        Err(vec![Bson::Document(bson::doc! { "code": 500, "message": "The server of the sandbox is gone." })])
    );
    assert!(backend.waiting.lock().is_empty());
}

#[test]
fn the_backend_answers_what_the_core_asked_under_its_number() {
    let backend = Arc::new(Backend::default());
    let (out, mut waiting) = mpsc::unbounded_channel();
    backend.reaches(out);
    let asking = {
        let backend = Arc::clone(&backend);
        threads().spawn(async move {
            am_core::agent::Backend::ask(&*backend, "agent.sys", vec![Bson::String("x".to_owned())]).await
        })
    };
    let frame = threads()
        .block_on(async { tokio::time::timeout(PATIENCE, waiting.recv()).await })
        .expect("in time")
        .expect("a frame");
    let (kind, id) = head(&frame[4..]).expect("a call");
    assert_eq!(kind, "call");
    assert!(id >= FIRST_ASK);
    // An answer for another number is for nobody.
    backend.answered(id + 1, br#"{"t":"result","ok":true,"value":1}"#.to_vec());
    backend.answered(id, br#"{"t":"result","ok":true,"value":"done","logs":[]}"#.to_vec());
    let called =
        threads().block_on(async { tokio::time::timeout(PATIENCE, asking).await }).expect("in time").expect("asked");
    assert_eq!(called.outcome, Ok(Bson::String("done".to_owned())));
}
