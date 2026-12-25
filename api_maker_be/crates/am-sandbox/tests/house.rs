//! A sandbox which houses programs of the backend ([`am_sandbox::house`]) : what the Edge Functions of a Supabase project
//! run in. With the sandboxes of this machine (`LocalHost`), and in containers of Deno when `AM_TEST_SANDBOX_DOCKER` says
//! that Docker is there.

#![expect(clippy::expect_used, reason = "a test states what it expects")]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use am_sandbox::agent::Supply;
use am_sandbox::docker::{Docker, DockerHost};
use am_sandbox::house::{Ended, Guest, House, Limits, NotStarted, Plan, Program};
use am_sandbox::{Account, Config, Deno, Environment, Host, Launch, LocalHost, Runtimes, Sandboxes, native};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

const ADMIN: &str = "608ea15e890e0c4d20101a4d";
const PATIENCE: Duration = Duration::from_secs(60);

/// Sandboxes on a host, whose names start with a prefix of their own.
fn sandboxes(host: Arc<dyn Host>) -> (Arc<Sandboxes>, String) {
    let folder = std::env::temp_dir().join(format!("am-houses-{}", uuid::Uuid::new_v4()));
    let some = uuid::Uuid::new_v4().simple().to_string();
    let prefix = format!("AM____h{}____user____", some.get(..6).unwrap_or_default());
    let sandboxes = Sandboxes::shared(Config {
        runtimes: Runtimes::built_in(),
        home: folder.join("runners"),
        native: native::Options { temp: Some(folder.join("work")), ..native::Options::default() },
        host,
        container_prefix: prefix.clone(),
        // The folder of the uploads is for the runners : a house is given nothing of it.
        binds: vec![format!("{}:/opt/am/work/uploads", std::env::temp_dir().display())],
        env: vec!["IS_INSIDE_SANDBOX=true".to_owned()],
        start_patience: PATIENCE,
        idle: Duration::from_secs(300),
        runners: 1,
        output: None,
    });
    (sandboxes, prefix)
}

fn local() -> (Arc<Sandboxes>, String) {
    let folder = std::env::temp_dir().join(format!("am-houses-{}", uuid::Uuid::new_v4()));
    sandboxes(Arc::new(LocalHost::new(Runtimes::built_in(), folder).expect("a host")))
}

/// The environment of a house : Deno, whose key tells it from the one of the code on Deno.
fn account(plan: Plan) -> Account {
    let mut environment = Environment::plain(Arc::new(Deno));
    environment.key = "edge_functions".to_owned();
    environment.house = Some(plan);
    Account { id: ADMIN.to_owned(), max: 1, environment, among_oldest: None, restart: None }
}

/// What a program wrote : its output and its error output.
type Heard = Arc<parking_lot::Mutex<(String, String)>>;

async fn start(house: &House, program: &Program) -> Result<(Guest, Heard), NotStarted> {
    let heard = Heard::default();
    let keeps = Arc::clone(&heard);
    let guest = house
        .start(
            program,
            Box::new(move |error, piece| {
                let mut heard = keeps.lock();
                let to = if error { &mut heard.1 } else { &mut heard.0 };
                to.push_str(&String::from_utf8_lossy(piece));
            }),
        )
        .await?;
    Ok((guest, heard))
}

fn shell(script: &str) -> Launch {
    Launch { program: "sh".to_owned(), args: vec!["-c".to_owned(), script.to_owned()], env: Vec::new() }
}

fn file(path: &str, holds: &str) -> (String, Arc<[u8]>) {
    (path.to_owned(), Arc::from(holds.as_bytes()))
}

async fn until(mut holds: impl AsyncFnMut() -> bool) -> bool {
    let deadline = tokio::time::Instant::now() + PATIENCE;
    while tokio::time::Instant::now() < deadline {
        if holds().await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

/// What holds for the houses of every host.
async fn programs_live_in_a_house(sandboxes: &Arc<Sandboxes>, one: &Account) {
    let house = sandboxes.house(one).await.expect("a house");
    assert_eq!(sandboxes.house(one).await.expect("the same one").name(), house.name());

    // Its files, its variables whatever they hold, its folder, what it is told.
    let program = Program {
        files: vec![file("app/a.txt", "first"), file("app/lib/b.txt", "second"), file("other/c.txt", "third")],
        whole: Some("app".to_owned()),
        variables: vec![("KEY".to_owned(), "two\nlines = 2".to_owned())],
        folder: "app/lib".to_owned(),
        launch: shell(
            "cat ../a.txt b.txt ../../other/c.txt; printf '%s' \"|$KEY|\"; read said; echo \"$said\" >&2; exit 3",
        ),
        input: b"hello\n".to_vec(),
    };
    let (guest, heard) = start(&house, &program).await.expect("started");
    assert_eq!(guest.wait().await, Ended::With(3));
    assert!(!guest.is_running());
    assert_eq!(*heard.lock(), ("firstsecondthird|two\nlines = 2|".to_owned(), "hello\n".to_owned()));

    // A second program : only what changed is sent. A file of the folder it is the whole of goes, one beside it stays.
    let program = Program {
        files: vec![file("app/a.txt", "changed")],
        launch: shell("cat ../a.txt; ls .. ; ls ../../other"),
        input: Vec::new(),
        ..program
    };
    let (guest, heard) = start(&house, &program).await.expect("started");
    assert_eq!(guest.wait().await, Ended::With(0));
    assert_eq!(heard.lock().0.split_whitespace().collect::<Vec<_>>(), ["changeda.txt", "lib", "c.txt"]);

    // What can not be started is said, and the house goes on.
    let none =
        Program { launch: Launch { program: "am-no-program".to_owned(), ..Launch::default() }, ..Program::default() };
    match start(&house, &none).await {
        Err(NotStarted::Refused(why)) => assert!(why.contains("am-no-program"), "{why}"),
        other => panic!("nothing starts : {:?}", other.map(|_| ())),
    }

    // A program which is let go ends, and so does what it started. While it runs, it keeps its house.
    let runs = Program { launch: shell("sleep 300 & echo up; wait"), ..Program::default() };
    let (guest, heard) = start(&house, &runs).await.expect("started");
    assert!(until(async || heard.lock().0.contains("up")).await);
    let shown = sandboxes.snapshot(Some(ADMIN)).await;
    assert_eq!((shown.len(), shown[0].runners, shown[0].environment.as_str()), (1, 1, "edge_functions"));
    sandboxes.sweep_with(&[(ADMIN.to_owned(), Duration::ZERO)].into()).await;
    assert!(guest.is_running() && !house.is_over(), "a house with a guest is in use");
    drop(guest);
    assert!(until(async || sandboxes.snapshot(Some(ADMIN)).await[0].runners == 0).await, "it is counted no more");

    // Its settings changed : the next program gets another house, the one which runs stays where it is until it ends.
    let (guest, _) = start(&house, &runs).await.expect("started");
    sandboxes.remove_account(ADMIN).await;
    assert!(house.is_over() && guest.is_running());
    let next = sandboxes.house(one).await.expect("another house");
    assert_ne!(next.name(), house.name());
    drop(guest);
    let host = Arc::clone(sandboxes.host());
    assert!(
        until(async || !host.names("AM____h").await.contains(&house.name().to_owned())).await,
        "it goes with its last guest"
    );
    // A house nothing uses goes like every sandbox.
    sandboxes.sweep_with(&[(ADMIN.to_owned(), Duration::ZERO)].into()).await;
    assert!(until(async || sandboxes.snapshot(Some(ADMIN)).await.is_empty()).await);
}

/// A house which may take more, or less, of its machine is another house : the one before takes no more programs, and
/// goes with its last guest.
async fn a_house_follows_its_limits(sandboxes: &Arc<Sandboxes>, one: &Account, limits: Limits) -> House {
    let before = sandboxes.house(one).await.expect("a house");
    let runs = Program { launch: shell("sleep 300"), ..Program::default() };
    let (guest, _) = start(&before, &runs).await.expect("started");
    let mut other = one.clone();
    other.environment.house.as_mut().expect("a plan").limits = limits;
    let after = sandboxes.house(&other).await.expect("another house");
    assert_ne!(after.name(), before.name());
    assert_eq!((after.limits(), after.image()), (limits, before.image()));
    assert!(before.is_over() && guest.is_running() && !after.is_over());
    assert_eq!(sandboxes.house(&other).await.expect("the same one").name(), after.name());
    drop(guest);
    let host = Arc::clone(sandboxes.host());
    assert!(until(async || !host.names("AM____h").await.contains(&before.name().to_owned())).await);
    after
}

/// A program of a house listens on a port of the loopback of its sandbox : the backend reaches it there.
async fn a_program_is_reached(house: &House, program: &Program) {
    let (guest, heard) = start(house, program).await.expect("started");
    let listens = until(async || heard.lock().0.contains('\n') || !guest.is_running()).await;
    assert!(listens && guest.is_running(), "{:?}", heard.lock());
    let port: u16 = heard.lock().0.trim().parse().expect("its port");
    let mut stream = house.connect(port).await.expect("it answers");
    stream.write_all(b"GET /hello HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n").await.expect("asked");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.expect("answered");
    assert!(answer.starts_with("HTTP/1.1 200") && answer.ends_with("you asked /hello"), "{answer}");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn programs_live_in_a_house_of_this_machine() {
    let (sandboxes, _) = local();
    let one =
        account(Plan { volume: Some(("am-never-made".to_owned(), "/opt/am/kept".to_owned())), ..Plan::default() });
    programs_live_in_a_house(&sandboxes, &one).await;
    let limits = Limits { memory: Some(512 << 20), processors: None, ..Limits::default() };
    a_house_follows_its_limits(&sandboxes, &one, limits).await;
    sandboxes.shutdown().await;
}

/// The Deno of this machine, when it has one.
fn has_deno() -> bool {
    std::process::Command::new("deno").arg("--version").output().is_ok_and(|output| output.status.success())
}

/// A server of Deno, which says its port once it listens.
const SERVER: &str = "Deno.serve({ hostname: '127.0.0.1', port: 0, onListen: ({ port }) => console.log(port) }, (request) => new Response('you asked ' + new URL(request.url).pathname));\n";

fn server() -> Program {
    let args = ["run", "--allow-net", "--no-prompt", "{work}/app/server.ts"].map(str::to_owned).to_vec();
    Program {
        files: vec![file("app/server.ts", SERVER)],
        folder: "app".to_owned(),
        launch: Launch { program: "deno".to_owned(), args, env: Vec::new() },
        ..Program::default()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_program_of_a_house_of_this_machine_is_reached_where_it_listens() {
    if !has_deno() {
        return;
    }
    let (sandboxes, _) = local();
    let house = sandboxes.house(&account(Plan::default())).await.expect("a house");
    assert!(house.is_here());
    a_program_is_reached(&house, &server()).await;
    sandboxes.shutdown().await;
}

/// The memory, the processors (in billionths) and the folders a container has, as Docker says them.
fn what_docker_gave(house: &House) -> String {
    let format = "{{.HostConfig.Memory}} {{.HostConfig.NanoCpus}} {{json .HostConfig.Binds}}";
    let said = std::process::Command::new("docker")
        .args(["inspect", "--format", format, house.name()])
        .output()
        .expect("docker answers");
    String::from_utf8_lossy(&said.stdout).into_owned()
}

/// The same in containers of Deno ; what is there only is there : a port of this machine at its own address, a volume
/// which outlives the container, the limits of the container.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn programs_live_in_a_house_of_docker() {
    if std::env::var_os("AM_TEST_SANDBOX_DOCKER").is_none() {
        return;
    }
    let docker = Docker::local();
    if !docker.is_there().await {
        return;
    }
    let supply = Supply {
        named: std::env::var_os("AM_TEST_SANDBOX_AGENT").map(PathBuf::from),
        beside: None,
        cache: std::env::temp_dir().join("am-sandbox-test-agent"),
        builder: String::new(),
    };
    let repository = "am/sandbox-test-houses";
    let host = Arc::new(DockerHost::new(docker.clone(), repository, supply, None));
    let (sandboxes, _) = sandboxes(Arc::clone(&host) as Arc<dyn Host>);
    let volume = format!("am-test-house-{}", uuid::Uuid::new_v4().simple());
    let plan = Plan {
        volume: Some((volume.clone(), "/opt/am/kept".to_owned())),
        limits: Limits { memory: Some(400 << 20), processors: Some(1.5), ..Limits::default() },
    };
    let one = account(plan);
    programs_live_in_a_house(&sandboxes, &one).await;

    let house = sandboxes.house(&one).await.expect("a house");
    assert!(!house.is_here());
    a_program_is_reached(&house, &server()).await;

    // A server which listens on 127.0.0.1 of this machine alone is there at the same address.
    let here = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let address = here.local_addr().expect("its address");
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = here.accept().await {
            tokio::spawn(async move {
                let mut asked = [0_u8; 1024];
                let _ = stream.read(&mut asked).await;
                let _ = stream
                    .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 11\r\nconnection: close\r\n\r\nfrom a host")
                    .await;
            });
        }
    });
    house.forward(address.port());
    house.forward(address.port());
    let code = format!(
        "const all = await Promise.all(Array.from({{ length: 20 }}, () => fetch('http://127.0.0.1:{port}/').then((a) => a.text())));\nconsole.log(new Set(all).size, all.length, all[0], await (await fetch('http://localhost:{port}/')).text());\nDeno.writeTextFileSync('/opt/am/kept/mark', 'kept');\n",
        port = address.port()
    );
    let args = ["run", "--allow-all", "--no-prompt", "{work}/asks.ts"].map(str::to_owned).to_vec();
    let asks = Program {
        files: vec![file("asks.ts", &code)],
        launch: Launch { program: "deno".to_owned(), args, env: Vec::new() },
        ..Program::default()
    };
    let (guest, heard) = start(&house, &asks).await.expect("started");
    assert_eq!(guest.wait().await, Ended::With(0), "{:?}", heard.lock());
    assert_eq!(heard.lock().0, "1 20 from a host from a host\n");

    // Its limits, and nothing of the folders of this machine.
    let said = what_docker_gave(&house);
    assert!(said.starts_with(&format!("{} 1500000000 ", 400 << 20)), "{said}");
    assert!(said.contains(&volume) && !said.contains("uploads"), "{said}");

    // A container which is gone : what runs in it was cut, and the next house is a new one, which finds the volume.
    let (guest, _) =
        start(&house, &Program { launch: shell("sleep 300"), ..Program::default() }).await.expect("started");
    docker.remove(house.name()).await;
    assert_eq!(guest.wait().await, Ended::Cut);
    match start(&house, &asks).await {
        Err(NotStarted::NoHouse(_)) => sandboxes.leave(&one, &house).await,
        other => panic!("a container which is gone starts nothing : {:?}", other.map(|_| ())),
    }
    let next = sandboxes.house(&one).await.expect("another house");
    assert_ne!(next.name(), house.name());
    let (guest, heard) = start(&next, &Program { launch: shell("cat /opt/am/kept/mark; env"), ..Program::default() })
        .await
        .expect("started");
    assert_eq!(guest.wait().await, Ended::With(0));
    let said = heard.lock().0.clone();
    assert!(said.starts_with("kept") && !said.contains("AM_SANDBOX_TOKEN"), "{said}");
    // Other limits : another container, which has them.
    let limits = Limits { memory: Some(300 << 20), processors: Some(1.0), ..Limits::default() };
    let limited = a_house_follows_its_limits(&sandboxes, &one, limits).await;
    let said = what_docker_gave(&limited);
    assert!(said.starts_with(&format!("{} 1000000000 ", 300 << 20)), "{said}");
    // Its volume outlives it, and goes when nothing uses it.
    assert!(!host.remove_volume(&volume).await, "a sandbox uses it");
    sandboxes.shutdown().await;
    assert!(host.remove_volume(&volume).await);
    assert!(!host.remove_volume(&volume).await, "it is gone");
    for image in docker.images_of(repository).await.unwrap_or_default() {
        docker.remove_image(&image).await;
    }
}
