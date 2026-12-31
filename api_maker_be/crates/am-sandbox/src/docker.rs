//! The containers of the accounts : the engine of Docker, and the host of sandboxes which runs on it
//! ([`DockerHost`]).
//!
//! The engine is asked over its API, where Docker listens on the system API Maker runs on ([`Docker::local`]) : its
//! socket on Linux and macOS, its named pipe on Windows. A sandbox is a container which runs the agent of API Maker (crate `am_agent`) : the backend
//! connects to the port the container publishes, once per runner, and from then on talks to the runner.
//!
//! A backend which shares its folders with the containers (it runs on their machine) gives each sandbox a folder of
//! its own for a Unix socket ([`DockerHost::with_sockets`]) and connects there : the frames of the runners then
//! pass through no network, and nothing of the port is in their way. Where nothing answers at the socket, the
//! address and the port are the way, as before.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bson::{Bson, Document, doc};
use bytes::Bytes;
use futures_util::future::BoxFuture;
use http::{Method, Request};
use http_body_util::{BodyExt as _, Full};
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt as _};
use tokio::net::TcpStream;

use crate::agent::{self, Core, CoreBytes, CoreKind, Machine, PerKind, Program, Supply, open_frame};
use crate::environment::Environment;
use crate::host::{Builds, Host, Start, Started};
use crate::{Error, Link, Printed};

/// Where the engine of Docker listens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endpoint {
    /// A socket of this machine.
    #[cfg(unix)]
    Socket(PathBuf),
    /// A named pipe of this machine.
    #[cfg(windows)]
    Pipe(String),
    /// `host:port`.
    Tcp(String),
}

/// The socket Docker listens on, on Linux, and on macOS where Docker Desktop links it.
#[cfg(unix)]
const DEFAULT_SOCKET: &str = "/var/run/docker.sock";
/// The sockets of the engines of macOS which do not link [`DEFAULT_SOCKET`], in the home folder : Docker Desktop
/// without its link, Colima, OrbStack, Rancher Desktop.
#[cfg(target_os = "macos")]
const SOCKETS_OF_THE_HOME: [&str; 4] =
    [".docker/run/docker.sock", ".colima/default/docker.sock", ".orbstack/run/docker.sock", ".rd/docker.sock"];
/// The named pipe of Docker Desktop on Windows.
#[cfg(windows)]
const DEFAULT_PIPE: &str = r"\\.\pipe\docker_engine";

/// The endpoint a value of `DOCKER_HOST` names : `unix:///path` (Linux, macOS), `npipe:////./pipe/name` (Windows),
/// `tcp://host:port` (without TLS : `tls`, `DOCKER_TLS_VERIFY`, asks for what this client does not do). `None` for what
/// this client can not reach (`ssh://`…, another system's kind) : the engine of the system is used then.
fn endpoint_of(host: &str, tls: bool) -> Option<Endpoint> {
    let host = host.trim();
    if let Some(path) = host.strip_prefix("unix://") {
        #[cfg(unix)]
        return (!path.is_empty()).then(|| Endpoint::Socket(PathBuf::from(path)));
        #[cfg(not(unix))]
        return {
            let _ = path;
            None
        };
    }
    if let Some(pipe) = host.strip_prefix("npipe://") {
        #[cfg(windows)]
        return (!pipe.is_empty()).then(|| Endpoint::Pipe(pipe.replace('/', "\\")));
        #[cfg(not(windows))]
        return {
            let _ = pipe;
            None
        };
    }
    let address = host.strip_prefix("tcp://")?.trim_end_matches('/');
    (!tls && !address.is_empty()).then(|| Endpoint::Tcp(address.to_owned()))
}

/// The engine of Docker.
#[derive(Debug, Clone)]
pub struct Docker {
    endpoint: Endpoint,
}

/// An answer of the engine : its status and its body.
type Answer = (u16, Bytes);

impl Docker {
    /// The engine of this machine : the one `DOCKER_HOST` names, as the docker command line reads it (the engine of the
    /// active context of a person who runs several, which API Maker Launchpad passes on), else where Docker listens on
    /// its system : `/var/run/docker.sock` on Linux; on macOS that socket, else the one an engine of the home folder made
    /// (Docker Desktop, Colima, OrbStack, Rancher Desktop); the named pipe of Docker Desktop on Windows.
    #[must_use]
    pub fn local() -> Self {
        let tls = std::env::var("DOCKER_TLS_VERIFY").is_ok_and(|verify| !verify.is_empty());
        match std::env::var("DOCKER_HOST").ok().and_then(|host| endpoint_of(&host, tls)) {
            Some(endpoint) => Self { endpoint },
            None => Self::of_the_system(),
        }
    }

    /// The engine where Docker listens on the system of this machine (see [`Docker::local`]).
    #[must_use]
    pub fn of_the_system() -> Self {
        #[cfg(target_os = "macos")]
        {
            let home = std::env::var_os("HOME").map(PathBuf::from);
            Self::at_socket(Self::socket_of_macos(Path::new(DEFAULT_SOCKET), home.as_deref()))
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            Self::at_socket(PathBuf::from(DEFAULT_SOCKET))
        }
        #[cfg(windows)]
        {
            Self { endpoint: Endpoint::Pipe(DEFAULT_PIPE.to_owned()) }
        }
        #[cfg(not(any(unix, windows)))]
        {
            Self { endpoint: Endpoint::Tcp("127.0.0.1:2375".to_owned()) }
        }
    }

    /// The engine at a socket of this machine.
    #[cfg(unix)]
    #[must_use]
    pub fn at_socket(path: PathBuf) -> Self {
        Self { endpoint: Endpoint::Socket(path) }
    }

    /// The socket of macOS : `default` where it is there, else the first socket of [`SOCKETS_OF_THE_HOME`] which is,
    /// else `default` (what is said when nothing answers names it).
    #[cfg(target_os = "macos")]
    fn socket_of_macos(default: &Path, home: Option<&Path>) -> PathBuf {
        if default.exists() {
            return default.to_owned();
        }
        let found = home
            .and_then(|home| SOCKETS_OF_THE_HOME.iter().map(|socket| home.join(socket)).find(|socket| socket.exists()));
        found.unwrap_or_else(|| default.to_owned())
    }

    /// Where the engine is asked.
    #[must_use]
    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    async fn ask(&self, method: Method, path: &str, body: Option<(&str, Vec<u8>)>) -> Result<Answer, Error> {
        let failed = |error: &dyn std::fmt::Display| Error::Sandbox(format!("Docker ({path}) : {error}"));
        match &self.endpoint {
            #[cfg(unix)]
            Endpoint::Socket(socket) => {
                let stream = tokio::net::UnixStream::connect(socket)
                    .await
                    .map_err(|error| failed(&format!("{} : {error}", socket.display())))?;
                exchange(stream, method, path, body).await.map_err(|error| failed(&error))
            }
            #[cfg(windows)]
            Endpoint::Pipe(pipe) => {
                let stream = open_pipe(pipe).await.map_err(|error| failed(&format!("{pipe} : {error}")))?;
                exchange(stream, method, path, body).await.map_err(|error| failed(&error))
            }
            Endpoint::Tcp(address) => {
                let stream =
                    TcpStream::connect(address).await.map_err(|error| failed(&format!("{address} : {error}")))?;
                exchange(stream, method, path, body).await.map_err(|error| failed(&error))
            }
        }
    }

    /// Asks the engine anything of its API (the Docker panel of the admin panel) : the status and the body of its
    /// answer. The error says why the engine could not be reached, in the words of the system.
    ///
    /// # Errors
    ///
    /// When the engine can not be reached.
    pub async fn api(&self, method: Method, path: &str, body: Option<(&str, Vec<u8>)>) -> Result<(u16, Bytes), String> {
        match &self.endpoint {
            #[cfg(unix)]
            Endpoint::Socket(socket) => {
                let stream = tokio::net::UnixStream::connect(socket)
                    .await
                    .map_err(|error| format!("connect {} : {error}", socket.display()))?;
                exchange(stream, method, path, body).await
            }
            #[cfg(windows)]
            Endpoint::Pipe(pipe) => {
                let stream = open_pipe(pipe).await.map_err(|error| format!("connect {pipe} : {error}"))?;
                exchange(stream, method, path, body).await
            }
            Endpoint::Tcp(address) => {
                let stream =
                    TcpStream::connect(address).await.map_err(|error| format!("connect {address} : {error}"))?;
                exchange(stream, method, path, body).await
            }
        }
    }

    /// Asks the engine anything of its API, its answer handed over piece by piece as it comes : the progress of an image
    /// being pulled, which takes minutes. Gives the status of the answer once it ended. The error says why the engine
    /// could not be reached, or why its answer broke off, in the words of the system.
    ///
    /// # Errors
    ///
    /// When the engine can not be reached, or its answer breaks off.
    pub async fn api_streamed(
        &self,
        method: Method,
        path: &str,
        body: Option<(&str, Vec<u8>)>,
        on_piece: &mut (dyn FnMut(&[u8]) + Send),
    ) -> Result<u16, String> {
        match &self.endpoint {
            #[cfg(unix)]
            Endpoint::Socket(socket) => {
                let stream = tokio::net::UnixStream::connect(socket)
                    .await
                    .map_err(|error| format!("connect {} : {error}", socket.display()))?;
                exchange_streamed(stream, method, path, body, on_piece).await
            }
            #[cfg(windows)]
            Endpoint::Pipe(pipe) => {
                let stream = open_pipe(pipe).await.map_err(|error| format!("connect {pipe} : {error}"))?;
                exchange_streamed(stream, method, path, body, on_piece).await
            }
            Endpoint::Tcp(address) => {
                let stream =
                    TcpStream::connect(address).await.map_err(|error| format!("connect {address} : {error}"))?;
                exchange_streamed(stream, method, path, body, on_piece).await
            }
        }
    }

    /// Asks, and takes any answer which is no success as an error with what the engine says.
    async fn done(&self, method: Method, path: &str, body: Option<(&str, Vec<u8>)>) -> Result<Bytes, Error> {
        let (status, answer) = self.ask(method, path, body).await?;
        if (200..300).contains(&status) || status == 304 {
            return Ok(answer);
        }
        Err(Error::Sandbox(format!("Docker ({path}) answered {status} : {}", message_of(&answer))))
    }

    /// Whether the engine answers.
    pub async fn is_there(&self) -> bool {
        self.ask(Method::GET, "/_ping", None).await.is_ok_and(|(status, _)| status == 200)
    }

    /// The machine the engine runs its containers on (`Arch` of `/version`).
    ///
    /// # Errors
    ///
    /// When the engine can not be asked, or names a machine API Maker has no agent for.
    pub async fn machine(&self) -> Result<Machine, Error> {
        let answer = self.done(Method::GET, "/version", None).await?;
        let arch = match am_value::json::parse(&String::from_utf8_lossy(&answer)) {
            Ok(Bson::Document(version)) => version.get_str("Arch").unwrap_or_default().to_owned(),
            _ => String::new(),
        };
        Machine::of_docker(&arch).ok_or_else(|| {
            Error::Sandbox(format!("Docker runs its containers on '{arch}' : there is no sandbox for it"))
        })
    }

    /// The processors the engine gives its containers (`NCPU` of `/info`) : the ones of its machine, which is a machine of
    /// its own on macOS and Windows. `None` when the engine does not say them.
    pub async fn processors(&self) -> Option<f64> {
        let answer = self.done(Method::GET, "/info", None).await.ok()?;
        let Ok(Bson::Document(info)) = am_value::json::parse(&String::from_utf8_lossy(&answer)) else { return None };
        info.get("NCPU").and_then(am_value::js::value::as_number).filter(|count| *count >= 1.0)
    }

    /// Whether an image with this name is on the machine.
    ///
    /// # Errors
    ///
    /// When the engine can not be asked.
    pub async fn has_image(&self, name: &str) -> Result<bool, Error> {
        let (status, _) = self.ask(Method::GET, &format!("/images/{}/json", escaped(name)), None).await?;
        Ok(status == 200)
    }

    /// The environment an image gives its containers (`Config.Env` : `NODE_VERSION=22.17.0`...). Empty when the
    /// image is not on the machine.
    ///
    /// # Errors
    ///
    /// When the engine can not be asked.
    pub async fn image_env(&self, name: &str) -> Result<Vec<String>, Error> {
        let (status, answer) = self.ask(Method::GET, &format!("/images/{}/json", escaped(name)), None).await?;
        if status != 200 {
            return Ok(Vec::new());
        }
        let Ok(Bson::Document(image)) = am_value::json::parse(&String::from_utf8_lossy(&answer)) else {
            return Ok(Vec::new());
        };
        let env = image.get_document("Config").ok().and_then(|config| config.get_array("Env").ok());
        Ok(env.map(|env| env.iter().filter_map(Bson::as_str).map(str::to_owned).collect()).unwrap_or_default())
    }

    /// Removes an image from the machine. Says whether it is gone : an image a container still uses stays.
    pub async fn remove_image(&self, name: &str) -> bool {
        let path = format!("/images/{}", escaped(name));
        self.ask(Method::DELETE, &path, None).await.is_ok_and(|(status, _)| status == 200 || status == 404)
    }

    /// Builds an image from the files of `context` (their paths, contents and modes), which hold a `Dockerfile`. Gives
    /// what the build printed (its last lines) with whether it worked.
    ///
    /// # Errors
    ///
    /// When the engine can not be asked, or a step of the build fails : with what the step said.
    pub async fn build(&self, name: &str, context: &[(&str, &[u8], u32)]) -> (Result<(), Error>, String) {
        let mut built = self.build_once(name, context).await;
        for _ in 0..2 {
            match &built.0 {
                Err(Error::Sandbox(said)) if lost_what_it_reused(said) => {
                    tracing::info!(image = name, "what a build reused was removed meanwhile : it is built again");
                    built = self.build_once(name, context).await;
                }
                _ => break,
            }
        }
        built
    }

    async fn build_once(&self, name: &str, context: &[(&str, &[u8], u32)]) -> (Result<(), Error>, String) {
        let path = format!("/build?t={}&rm=1&forcerm=1", escaped(name));
        let answer = match self.done(Method::POST, &path, Some(("application/x-tar", tar(context)))).await {
            Ok(answer) => answer,
            Err(error) => {
                let log = error.to_string();
                return (Err(error), log);
            }
        };
        // The answer is one object per line : what each step printed, and what went wrong.
        let text = String::from_utf8_lossy(&answer);
        let mut printed: Vec<String> = Vec::new();
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            let Ok(Bson::Document(step)) = am_value::json::parse(line) else { continue };
            if let Ok(error) = step.get_str("error") {
                printed.push(format!("{error}\n"));
                let log = last_lines(&printed);
                let before = printed.iter().rev().take(15).rev().cloned().collect::<Vec<String>>().join("");
                return (
                    Err(Error::Sandbox(format!("the image '{name}' could not be built : {error}\n{before}"))),
                    log,
                );
            }
            if let Ok(stream) = step.get_str("stream") {
                printed.push(stream.to_owned());
            }
        }
        (Ok(()), last_lines(&printed))
    }

    /// Makes a container and starts it. Gives its id.
    ///
    /// # Errors
    ///
    /// When the engine refuses : [`Error::NoImage`] when the image of the container is not on the machine.
    pub async fn run(&self, name: &str, config: &Document) -> Result<String, Error> {
        let body = am_value::json::to_string(&Bson::Document(config.clone())).into_bytes();
        let path = format!("/containers/create?name={}", escaped(name));
        let (status, answer) = self.ask(Method::POST, &path, Some(("application/json", body))).await?;
        if status == 404 {
            // The engine has no such image : whoever keeps the machine tidy removed it.
            return Err(Error::NoImage(config.get_str("Image").unwrap_or_default().to_owned()));
        }
        if !(200..300).contains(&status) {
            return Err(Error::Sandbox(format!("Docker ({path}) answered {status} : {}", message_of(&answer))));
        }
        let id = match am_value::json::parse(&String::from_utf8_lossy(&answer)) {
            Ok(Bson::Document(made)) => made.get_str("Id").unwrap_or_default().to_owned(),
            _ => String::new(),
        };
        if id.is_empty() {
            return Err(Error::Sandbox(format!("Docker made no container '{name}'")));
        }
        if let Err(error) = self.done(Method::POST, &format!("/containers/{id}/start"), None).await {
            self.remove(&id).await;
            return Err(error);
        }
        Ok(id)
    }

    /// A file of an image : a container is made of the image, never started, and removed once the file is read.
    /// `None` when the image holds no such file.
    ///
    /// # Errors
    ///
    /// When the engine can not be asked : [`Error::NoImage`] when the image is not on the machine.
    pub async fn file_of_image(&self, image: &str, path: &str) -> Result<Option<Vec<u8>>, Error> {
        let mut config = Document::new();
        config.insert("Image", image);
        let body = am_value::json::to_string(&Bson::Document(config)).into_bytes();
        let (status, answer) = self.ask(Method::POST, "/containers/create", Some(("application/json", body))).await?;
        if status == 404 {
            return Err(Error::NoImage(image.to_owned()));
        }
        if !(200..300).contains(&status) {
            return Err(Error::Sandbox(format!(
                "Docker (/containers/create) answered {status} : {}",
                message_of(&answer)
            )));
        }
        let id = match am_value::json::parse(&String::from_utf8_lossy(&answer)) {
            Ok(Bson::Document(made)) => made.get_str("Id").unwrap_or_default().to_owned(),
            _ => String::new(),
        };
        if id.is_empty() {
            return Err(Error::Sandbox(format!("Docker made no container of the image '{image}'")));
        }
        let asked = format!("/containers/{id}/archive?path={}", escaped(path));
        let read = self.ask(Method::GET, &asked, None).await;
        self.remove(&id).await;
        let (status, archive) = read?;
        match status {
            404 => Ok(None),
            status if (200..300).contains(&status) => Ok(first_file(&archive)),
            status => Err(Error::Sandbox(format!("Docker ({asked}) answered {status} : {}", message_of(&archive)))),
        }
    }

    /// The port of this machine a port of a container is published on.
    ///
    /// # Errors
    ///
    /// When the engine can not be asked, or the port is not published.
    pub async fn published_port(&self, container: &str, port: u16) -> Result<u16, Error> {
        self.published(container, port).await.map(|(port, _)| port)
    }

    /// The port of this machine a port of a container is published on, and the address the container has on the
    /// network of the containers, when it has one.
    ///
    /// # Errors
    ///
    /// When the engine can not be asked, or the port is not published.
    pub async fn published(&self, container: &str, port: u16) -> Result<(u16, Option<std::net::IpAddr>), Error> {
        let answer = self.done(Method::GET, &format!("/containers/{container}/json"), None).await?;
        let Ok(Bson::Document(described)) = am_value::json::parse(&String::from_utf8_lossy(&answer)) else {
            return Err(Error::Sandbox(format!("container {container} is not described")));
        };
        let network = described.get_document("NetworkSettings").ok();
        let published = network
            .and_then(|network| network.get_document("Ports").ok())
            .and_then(|ports| ports.get_array(format!("{port}/tcp")).ok())
            .and_then(|bindings| bindings.first())
            .and_then(Bson::as_document)
            .and_then(|binding| binding.get_str("HostPort").ok())
            .and_then(|port| port.parse::<u16>().ok());
        // The address on the default network, else on the first network the container is on.
        let address =
            |of: &Document| of.get_str("IPAddress").ok().and_then(|address| address.parse::<std::net::IpAddr>().ok());
        let own = network.and_then(address).or_else(|| {
            let networks = network.and_then(|network| network.get_document("Networks").ok())?;
            networks.values().filter_map(Bson::as_document).find_map(address)
        });
        published
            .map(|port| (port, own))
            .ok_or_else(|| Error::Sandbox(format!("port {port} of container {container} is not published")))
    }

    /// The last lines a container printed : what tells why it did not start.
    pub async fn logs(&self, container: &str) -> String {
        let path = format!("/containers/{container}/logs?stdout=1&stderr=1&tail=40");
        match self.ask(Method::GET, &path, None).await {
            // Without a terminal every piece of the log has a header of 8 bytes : the stream, and its length.
            Ok((200, bytes)) => {
                let mut text = String::new();
                let mut rest = &bytes[..];
                while rest.len() >= 8 {
                    let length = u32::from_be_bytes([rest[4], rest[5], rest[6], rest[7]]) as usize;
                    let end = (8 + length).min(rest.len());
                    text.push_str(&String::from_utf8_lossy(&rest[8..end]));
                    rest = &rest[end..];
                }
                text
            }
            _ => String::new(),
        }
    }

    /// Removes a container, running or not. A container which is not there is no error.
    pub async fn remove(&self, container: &str) {
        let path = format!("/containers/{}?force=true&v=true", escaped(container));
        if let Err(error) = self.ask(Method::DELETE, &path, None).await {
            tracing::warn!(container, %error, "a container could not be removed");
        }
    }

    /// The names of the containers, running or not, whose names start with `prefix`.
    ///
    /// # Errors
    ///
    /// When the engine can not be asked.
    pub async fn names_starting_with(&self, prefix: &str) -> Result<Vec<String>, Error> {
        let filters = am_value::json::to_string(&Bson::Document(doc! { "name": [format!("^/{prefix}")] }));
        let path = format!("/containers/json?all=true&filters={}", escaped(&filters));
        let answer = self.done(Method::GET, &path, None).await?;
        let Ok(Bson::Array(containers)) = am_value::json::parse(&String::from_utf8_lossy(&answer)) else {
            return Ok(Vec::new());
        };
        let names = containers
            .iter()
            .filter_map(Bson::as_document)
            .filter_map(|container| container.get_array("Names").ok())
            .filter_map(|names| names.first().and_then(Bson::as_str))
            .map(|name| name.trim_start_matches('/').to_owned())
            .filter(|name| name.starts_with(prefix))
            .collect();
        Ok(names)
    }

    /// The images of a repository which are on the machine, by their names (`am/sandbox-rs:0219f36f1ee5dacb`).
    ///
    /// # Errors
    ///
    /// When the engine can not be asked.
    pub async fn images_of(&self, repository: &str) -> Result<Vec<String>, Error> {
        let filters = am_value::json::to_string(&Bson::Document(doc! { "reference": [repository] }));
        let path = format!("/images/json?filters={}", escaped(&filters));
        let answer = self.done(Method::GET, &path, None).await?;
        let Ok(Bson::Array(images)) = am_value::json::parse(&String::from_utf8_lossy(&answer)) else {
            return Ok(Vec::new());
        };
        let start = format!("{repository}:");
        let names = images
            .iter()
            .filter_map(Bson::as_document)
            .filter_map(|image| image.get_array("RepoTags").ok())
            .flat_map(|tags| tags.iter().filter_map(Bson::as_str))
            .filter(|name| name.starts_with(&start))
            .map(str::to_owned)
            .collect();
        Ok(names)
    }

    /// Removes a volume : `false` when there is none of that name, something uses it, or the engine did not answer.
    pub async fn remove_volume(&self, name: &str) -> bool {
        let path = format!("/volumes/{}", escaped(name));
        self.ask(Method::DELETE, &path, None).await.is_ok_and(|(status, _)| status == 204)
    }
}

/// One request on one connection.
/// The named pipe of the engine, opened : a pipe whose instances are all busy is tried again a little later, as the
/// clients of Docker do.
#[cfg(windows)]
async fn open_pipe(pipe: &str) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    /// `ERROR_PIPE_BUSY` of Windows.
    const PIPE_BUSY: i32 = 231;
    let mut tries = 0;
    loop {
        match tokio::net::windows::named_pipe::ClientOptions::new().open(pipe) {
            Err(error) if error.raw_os_error() == Some(PIPE_BUSY) && tries < 50 => {
                tries += 1;
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            opened => return opened,
        }
    }
}

/// The connection of one request to the engine, closed when the request is over or given up : the engine ends a build whose
/// caller is gone, and would go on with it for a connection which stays open.
struct Connection(tokio::task::JoinHandle<()>);

impl Drop for Connection {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn exchange<S>(stream: S, method: Method, path: &str, body: Option<(&str, Vec<u8>)>) -> Result<Answer, String>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut sender, connection) =
        hyper::client::conn::http1::handshake(TokioIo::new(stream)).await.map_err(|error| error.to_string())?;
    let _connection = Connection(tokio::spawn(async move {
        let _ = connection.await;
    }));
    let mut request = Request::builder().method(method).uri(path).header("host", "docker");
    let bytes = match body {
        Some((kind, bytes)) => {
            request = request.header("content-type", kind);
            bytes
        }
        None => Vec::new(),
    };
    let request = request.body(Full::new(Bytes::from(bytes))).map_err(|error| error.to_string())?;
    let response = sender.send_request(request).await.map_err(|error| error.to_string())?;
    let status = response.status().as_u16();
    let body = response.into_body().collect().await.map_err(|error| error.to_string())?.to_bytes();
    Ok((status, body))
}

/// One request on one connection, the body of its answer handed over piece by piece as it comes.
async fn exchange_streamed<S>(
    stream: S,
    method: Method,
    path: &str,
    body: Option<(&str, Vec<u8>)>,
    on_piece: &mut (dyn FnMut(&[u8]) + Send),
) -> Result<u16, String>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut sender, connection) =
        hyper::client::conn::http1::handshake(TokioIo::new(stream)).await.map_err(|error| error.to_string())?;
    let _connection = Connection(tokio::spawn(async move {
        let _ = connection.await;
    }));
    let mut request = Request::builder().method(method).uri(path).header("host", "docker");
    let bytes = match body {
        Some((kind, bytes)) => {
            request = request.header("content-type", kind);
            bytes
        }
        None => Vec::new(),
    };
    let request = request.body(Full::new(Bytes::from(bytes))).map_err(|error| error.to_string())?;
    let response = sender.send_request(request).await.map_err(|error| error.to_string())?;
    let status = response.status().as_u16();
    let mut body = response.into_body();
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|error| error.to_string())?;
        if let Some(data) = frame.data_ref() {
            on_piece(data);
        }
    }
    Ok(status)
}

/// What the engine says went wrong : the `message` of its answer, or the answer itself.
#[must_use]
pub fn message_of(answer: &[u8]) -> String {
    let text = String::from_utf8_lossy(answer);
    match am_value::json::parse(&text) {
        Ok(Bson::Document(answer)) if answer.get_str("message").is_ok() => {
            answer.get_str("message").unwrap_or_default().to_owned()
        }
        _ => text.trim().to_owned(),
    }
}

/// A text as a part of a path or a query.
#[must_use]
pub fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(char::from(byte)),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Files as an archive (`ustar`) : what a build of an image takes as its context.
fn tar(files: &[(&str, &[u8], u32)]) -> Vec<u8> {
    const BLOCK: usize = 512;
    let mut archive = Vec::new();
    for (path, content, mode) in files {
        let mut header = [0_u8; BLOCK];
        let name = path.as_bytes();
        header[..name.len().min(100)].copy_from_slice(&name[..name.len().min(100)]);
        let field = |header: &mut [u8; BLOCK], at: usize, width: usize, value: u64| {
            let text = format!("{value:0width$o}", width = width - 1);
            header[at..at + width - 1].copy_from_slice(text.as_bytes());
        };
        field(&mut header, 100, 8, u64::from(*mode));
        field(&mut header, 108, 8, 0);
        field(&mut header, 116, 8, 0);
        field(&mut header, 124, 12, content.len() as u64);
        field(&mut header, 136, 12, 0);
        header[156] = b'0';
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        // The checksum is counted with its own field as spaces.
        header[148..156].copy_from_slice(b"        ");
        let sum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
        let text = format!("{sum:06o}\0 ");
        header[148..156].copy_from_slice(text.as_bytes());
        archive.extend_from_slice(&header);
        archive.extend_from_slice(content);
        archive.resize(archive.len().div_ceil(BLOCK) * BLOCK, 0);
    }
    archive.resize(archive.len() + 2 * BLOCK, 0);
    archive
}

/// The first file of an archive (`ustar`) : what the engine answers for a file of a container. What else an archive
/// holds before it (the header of a long name, a folder) is passed.
fn first_file(archive: &[u8]) -> Option<Vec<u8>> {
    const BLOCK: usize = 512;
    let mut at = 0;
    while at + BLOCK <= archive.len() {
        let header = &archive[at..at + BLOCK];
        if header.iter().all(|byte| *byte == 0) {
            return None;
        }
        let size =
            std::str::from_utf8(&header[124..136]).ok()?.trim_matches(|letter: char| letter == '\0' || letter == ' ');
        let size = usize::from_str_radix(size, 8).ok()?;
        let content = at + BLOCK;
        let end = content.checked_add(size)?;
        if end > archive.len() {
            return None;
        }
        if matches!(header[156], b'0' | 0) {
            return Some(archive[content..end].to_vec());
        }
        at = content + size.div_ceil(BLOCK) * BLOCK;
    }
    None
}

/// FNV-1a, 64 bit : a name for what an image is made of.
pub(crate) struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    /// What was added so far.
    pub(crate) fn value(&self) -> u64 {
        self.0
    }

    pub(crate) fn add(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= u64::from(*byte);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
        // A separator : two pieces are not the same as one of both.
        self.0 ^= 0xff;
        self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
    }
}

/// A core of API Maker as the host keeps it between images : the file it was read from and its name ([`Core::digest`]),
/// without its bytes. A library is some 45 MB, and the names of the images ask for the core of each kind in use (the
/// removal of images no account asks for, 10 minutes after the start and every hour) : kept whole, each kind in use
/// held 45 MB of the server for as long as it ran. Its bytes are read again when an image is built with it.
#[derive(Debug)]
struct KeptCore {
    /// The file it was read from, its links followed : a link moved to another version later (`current` of an
    /// installation) does not change it.
    file: PathBuf,
    /// The name of its bytes.
    digest: String,
}

impl KeptCore {
    /// What is kept of a core read from `file`.
    async fn of(file: &Path, core: Core) -> Self {
        let file = tokio::fs::canonicalize(file).await.unwrap_or_else(|_| file.to_path_buf());
        Self { file, digest: core.digest }
    }

    /// The bytes of the core, read again. An error when the file is not what was read the first time : it was
    /// replaced while the server ran, and the images of the server are built with the core it found, until it is
    /// started again.
    async fn read_again(&self) -> Result<Vec<u8>, Error> {
        let bytes = tokio::fs::read(&self.file).await.map_err(|error| {
            Error::Sandbox(format!("the core could not be read again ({}) : {error}", self.file.display()))
        })?;
        if agent::digest_of(&bytes) != self.digest {
            return Err(Error::Sandbox(format!(
                "the core changed since this server read it ({}) : start the server again to build the images of the sandboxes with it",
                self.file.display()
            )));
        }
        Ok(bytes)
    }
}

/// What an image of an environment is built with for its runner : the library of its kind, and the core next to it
/// when that library is a door to it.
#[derive(Debug, Clone, Copy)]
struct ImageCore<'a> {
    kind: CoreKind,
    library: &'a KeptCore,
    core: Option<&'a KeptCore>,
}

impl ImageCore<'_> {
    /// A name for what the libraries hold : an image with another core is another image.
    fn digest(&self) -> String {
        match self.core {
            Some(core) => format!("{}{}", self.library.digest, core.digest),
            None => self.library.digest.clone(),
        }
    }

    /// The bytes of the libraries, read again ([`KeptCore::read_again`]).
    async fn read_again(&self) -> Result<(CoreKind, Vec<u8>, Option<Vec<u8>>), Error> {
        let library = self.library.read_again().await?;
        let core = match self.core {
            Some(core) => Some(core.read_again().await?),
            None => None,
        };
        Ok((self.kind, library, core))
    }
}

/// The most bytes of the log of a build which are kept : its end, where a failure is.
const MOST_BUILD_LOG: usize = 64 * 1024;

/// The end of what a build printed, at most [`MOST_BUILD_LOG`] bytes.
fn last_lines(printed: &[String]) -> String {
    let text = printed.concat();
    if text.len() <= MOST_BUILD_LOG {
        return text;
    }
    let mut cut = text.len() - MOST_BUILD_LOG;
    while !text.is_char_boundary(cut) {
        cut += 1;
    }
    format!("…\n{}", &text[cut..])
}

/// Whether a build stopped because a layer it had just found in the cache of the engine went away : an image which is
/// removed at that moment (`keep_images` of a host, another server of the machine) takes with it the layers only it
/// used. Nothing is wrong with the build : the next one does not find those layers, and makes them.
fn lost_what_it_reused(said: &str) -> bool {
    said.contains("failed to get digest sha256:")
        || said.contains("No such image: sha256:")
        || said.contains("layer does not exist")
}

/// The host of sandboxes of the engine of Docker : the images are built there, and every sandbox is a container.
#[derive(Debug)]
pub struct DockerHost {
    docker: Docker,
    /// The repository of the images of the sandboxes (`am/sandbox-rs`).
    repository: String,
    /// Where the agent of the images comes from.
    agent: Supply,
    /// The agent, found or built the first time it is needed.
    program: tokio::sync::OnceCell<Program>,
    /// The builds which are going on, by the names of their images : a second run which needs one waits for it.
    building: parking_lot::Mutex<HashMap<String, Arc<tokio::sync::OnceCell<()>>>>,
    /// Who is told of the builds.
    builds: Option<Arc<dyn Builds>>,
    /// Where the core for the runners is looked for : files the addon of Node-API may be (the libraries
    /// of the other languages are next to each), or folders which hold all of them. The first place which has the
    /// library of a kind for the machine of the containers gives it.
    core_files: Vec<PathBuf>,
    /// The sources the core has to be built from (`am_build::BUILD` of the backend) : one built from others would
    /// answer as another version of API Maker. `None` : a core of any build is taken.
    core_build: Option<String>,
    /// The core of each kind, looked for the first time an image of a runtime which loads it is needed. None : the
    /// images of those runtimes are built without it.
    cores: PerKind<tokio::sync::OnceCell<Option<KeptCore>>>,
    /// The folder of this machine the sandboxes get their sockets in, a folder of its own for each
    /// ([`DockerHost::with_sockets`]). `None` : no sandbox gets one.
    sockets: Option<PathBuf>,
    /// What nobody uses any more in that folder is taken away before the first sandbox gets its own ([`sweep`]).
    swept: tokio::sync::OnceCell<()>,
    /// The folder of the socket of each sandbox this process started, by what the sandbox is removed by.
    folders: parking_lot::Mutex<HashMap<String, PathBuf>>,
    /// The processors the engine has, once it said them : it refuses a container which may take more
    /// ([`Docker::processors`]).
    processors: std::sync::OnceLock<f64>,
    /// A sandbox was given a folder for its socket, started, and nothing answered at the socket : the folder this
    /// process makes is not the folder its containers are given (a `/tmp` of its own, an engine which runs in a
    /// machine of its own), or their agents can not listen there. No sandbox is given one any more.
    no_sockets: std::sync::atomic::AtomicBool,
    /// Whoever runs this server said that the folder of the sockets is one the containers see too : a sandbox is reached at
    /// its socket, and none of its ports is published on this machine ([`DockerHost::without_ports`]).
    only_sockets: std::sync::atomic::AtomicBool,
}

impl DockerHost {
    /// A host on an engine of Docker, whose images are named `repository:<hash>`.
    #[must_use]
    pub fn new(docker: Docker, repository: &str, agent: Supply, builds: Option<Arc<dyn Builds>>) -> Self {
        Self {
            docker,
            repository: repository.to_owned(),
            agent,
            program: tokio::sync::OnceCell::new(),
            building: parking_lot::Mutex::default(),
            builds,
            core_files: Vec::new(),
            core_build: None,
            cores: PerKind::default(),
            sockets: None,
            swept: tokio::sync::OnceCell::new(),
            folders: parking_lot::Mutex::default(),
            processors: std::sync::OnceLock::new(),
            no_sockets: std::sync::atomic::AtomicBool::new(false),
            only_sockets: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// The limits of a sandbox as the engine takes them : it refuses a container which may take more processors than it
    /// has, where an account says the same for a large server and for a small one. All of them is no limit.
    async fn held_to(&self, mut limits: crate::house::Limits) -> crate::house::Limits {
        if let Some(asked) = limits.processors {
            let has = match self.processors.get() {
                Some(has) => Some(*has),
                // (An engine which does not say it now is asked again for the next sandbox.)
                None => self.docker.processors().await.map(|has| *self.processors.get_or_init(|| has)),
            };
            limits.processors = Some(asked).filter(|asked| has.is_none_or(|has| *asked < has));
        }
        limits
    }

    /// The host with a folder of this machine for the sockets of its sandboxes : each sandbox gets a folder of its
    /// own below it, bound into its container, and its agent listens on a Unix socket there beside its port. For a
    /// backend which runs on the machine of the containers : the two see the same folder, and a connection to the
    /// socket passes through no network. `folder` is for such sockets alone (a folder in it which nobody used for a
    /// while, and at whose socket nothing answers, is taken away when the first sandbox starts), and has a short
    /// path : the path of a Unix socket is at most about a hundred bytes ([`MOST_OF_A_SOCKET_PATH`] ; a longer one
    /// gives no sockets, as before). Several servers of one machine may share it : each sandbox has its own folder.
    ///
    /// Nothing depends on it : where the folder is not shared after all (the engine runs in a machine of its own, or
    /// the backend in a container), or the agent can not listen there, no agent answers at the socket and every
    /// sandbox is reached as before.
    #[must_use]
    pub fn with_sockets(mut self, folder: PathBuf) -> Self {
        // (A folder for a sandbox, and the socket in it.)
        let longest = folder.as_os_str().len() + 1 + 16 + 1 + agent::SOCKET_NAME.len();
        if longest <= MOST_OF_A_SOCKET_PATH {
            self.sockets = Some(folder);
        } else {
            tracing::debug!(folder = %folder.display(), "the folder of the sockets of the sandboxes has too long a path : the sandboxes are reached by their ports");
        }
        self
    }

    /// The host whose sandboxes are reached at their sockets alone ([`DockerHost::with_sockets`]) : no port of a sandbox is
    /// published. What publishes one is a process more for each sandbox, and a port of this machine others could find. For
    /// whoever knows that the folder is one the containers see too. When a sandbox does not answer there after all, the next
    /// ones get their ports again.
    #[must_use]
    pub fn without_ports(self) -> Self {
        self.only_sockets.store(self.sockets.is_some(), std::sync::atomic::Ordering::Relaxed);
        self
    }

    /// The folder of this machine a sandbox gets for its socket, made anew for it : `None` when the host gives none,
    /// or when it can not be made (the sandbox is reached by its port then).
    async fn socket_folder(&self, name: &str) -> Option<PathBuf> {
        if self.no_sockets.load(std::sync::atomic::Ordering::Relaxed) {
            return None;
        }
        let sockets = self.sockets.clone()?;
        self.swept
            .get_or_init(|| async {
                let sockets = sockets.clone();
                let _ = tokio::task::spawn_blocking(move || sweep(&sockets, LEFT_ALONE)).await;
            })
            .await;
        let folder = sockets.join(folder_name(name));
        let making = folder.clone();
        match tokio::task::spawn_blocking(move || make_own(&making)).await {
            Ok(Ok(())) => Some(folder),
            Ok(Err(error)) => {
                tracing::debug!(%error, folder = %folder.display(), "no folder for the socket of a sandbox : its port is the way");
                None
            }
            Err(_) => None,
        }
    }

    /// The host with the core for its images : the library the runner of each runtime loads (an addon
    /// of Node-API, a library of functions of C : see [`CoreKind`]). `places` are files the addon of Node-API may be (the other libraries are looked for next to
    /// each, under the names they are delivered with) or folders which hold all of them. The first library of a kind
    /// which is one for the machine of the containers, built from the sources `build` names (any, without a name),
    /// goes into every image of the runtimes which load it, next to the runner, and the runner of such an image has
    /// an agent. A kind whose library is in none of the places has images without it : the host says so, once.
    #[must_use]
    pub fn with_core(mut self, places: Vec<PathBuf>, build: Option<String>) -> Self {
        self.core_files = places;
        self.core_build = build;
        self
    }

    /// The core of a kind, when one of the places it is looked for in has it.
    async fn core(&self, kind: CoreKind) -> Option<&KeptCore> {
        let found = self.cores.of(kind).get_or_init(|| async {
            if self.core_files.is_empty() {
                return None;
            }
            let machine = self.docker.machine().await.ok()?;
            for place in &self.core_files {
                let file = &kind.beside(place);
                let Ok(bytes) = tokio::fs::read(file).await else { continue };
                // A core of other sources than the backend's is another version of API Maker : it is left out.
                let built_from = agent::build_of(&bytes).map(str::to_owned);
                if let (Some(wanted), true) = (&self.core_build, built_from.as_deref() != self.core_build.as_deref()) {
                    tracing::warn!(
                        file = %file.display(), built_from = built_from.as_deref().unwrap_or("?"), %wanted,
                        "the core of the sandboxes was built from other sources than this server : it is left out, until it is built again (scripts/dev/sandbox-core.sh)"
                    );
                    continue;
                }
                match Core::of(bytes, machine) {
                    Some(core) => {
                        tracing::info!(file = %file.display(), kind = ?kind, "the sandboxes are built with the core : their runners have an agent");
                        // Its bytes go : they are read again for an image which is built with it.
                        return Some(KeptCore::of(file, core).await);
                    }
                    None => tracing::warn!(file = %file.display(), target = machine.target(), "this is no core for the machine of the containers : it is not used"),
                }
            }
            // Never without a word : a sandbox without its agent has the server answer what its code asks of `g.sys`.
            // The files of this kind, not the places : the others' files are named as they are delivered.
            let looked_in: Vec<PathBuf> = self.core_files.iter().map(|place| kind.beside(place)).collect();
            tracing::warn!(
                kind = ?kind, ?looked_in,
                "no core for the sandboxes was found : their runners have no agent, and this server answers what their code asks of g.sys until it is there (scripts/dev/sandbox-core.sh builds it)"
            );
            None
        });
        found.await.as_ref()
    }

    /// The core an image of an environment is built with : the library the runner of its runtime loads, when there
    /// is one for the machine of the containers, with the core next to it when that library is a door to it.
    async fn core_of(&self, environment: &Environment) -> Option<ImageCore<'_>> {
        // A sandbox which houses programs of the backend has no runner to load one.
        if environment.house.is_some() {
            return None;
        }
        let kind = environment.runtime.core()?;
        let library = self.core(kind).await?;
        // A door without the core opens on nothing : the runner has no agent, as when the library is missing.
        let core = if kind.is_door() { Some(self.core(CoreKind::Ffi).await?) } else { None };
        Some(ImageCore { kind, library, core })
    }

    /// The name of the image of an environment built with `core`.
    fn name_of(&self, environment: &Environment, program: &Program, core: Option<ImageCore<'_>>) -> String {
        let holds = core.map(|core| (core.kind, core.digest()));
        environment.image_name_with(
            &self.repository,
            program,
            holds.as_ref().map(|(kind, digest)| (*kind, digest.as_str())),
        )
    }

    /// The engine.
    #[must_use]
    pub fn docker(&self) -> &Docker {
        &self.docker
    }

    /// The agent for the images : found or built the first time it is needed (see [`Supply`]). A failure is not
    /// kept : the next image tries again.
    ///
    /// # Errors
    ///
    /// When no agent can be found or built for the machine of the containers.
    pub async fn program(&self) -> Result<&Program, Error> {
        self.program.get_or_try_init(|| self.agent.program(&self.docker)).await
    }

    /// The name the image of an environment has.
    ///
    /// # Errors
    ///
    /// See [`DockerHost::program`].
    pub async fn image_name(&self, environment: &Environment) -> Result<String, Error> {
        let program = self.program().await?;
        Ok(self.name_of(environment, program, self.core_of(environment).await))
    }

    /// The image of an environment, built when it is not on the machine. One build at a time per image : the runs
    /// which need it meanwhile wait for it.
    async fn ensure(&self, environment: &Environment, account: &str) -> Result<String, Error> {
        let program = self.program().await?;
        let core = self.core_of(environment).await;
        let name = self.name_of(environment, program, core);
        if self.docker.has_image(&name).await? {
            if let Some(builds) = &self.builds {
                builds.present(account, environment, &name);
            }
            return Ok(name);
        }
        let cell = Arc::clone(self.building.lock().entry(name.clone()).or_default());
        let built = cell
            .get_or_try_init(|| async {
                // Built by another run while this one waited for the lock.
                if self.docker.has_image(&name).await? {
                    return Ok(());
                }
                tracing::info!(image = %name, runtime = environment.runtime.name(), "building the image of the sandboxes");
                if let Some(builds) = &self.builds {
                    builds.started(account, environment, &name);
                }
                // The core of API Maker goes next to the runner : the runner loads it from there. Its bytes are read
                // again for the build : the host keeps its name, not them.
                let core = match core {
                    Some(core) => core.read_again().await.map(Some),
                    None => Ok(None),
                };
                let (built, log) = match core {
                    Ok(core) => {
                        let context = environment.context_with(
                            program,
                            core.as_ref().map(|(kind, library, core)| CoreBytes {
                                kind: *kind,
                                library,
                                core: core.as_deref(),
                            }),
                        );
                        let files: Vec<(&str, &[u8], u32)> = context
                            .iter()
                            .map(|(path, content, mode)| (path.as_str(), content.as_slice(), *mode))
                            .collect();
                        self.docker.build(&name, &files).await
                    }
                    Err(error) => (Err(error), String::new()),
                };
                if let Some(builds) = &self.builds {
                    let failed = built.as_ref().err().map(ToString::to_string);
                    builds.finished(account, environment, &name, failed.as_deref(), &log);
                }
                built
            })
            .await;
        self.building.lock().remove(&name);
        built.map(|()| name)
    }
}

impl Host for DockerHost {
    fn gives_sockets(&self) -> bool {
        self.sockets.is_some() && !self.no_sockets.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn image<'a>(&'a self, environment: &'a Environment, account: &'a str) -> BoxFuture<'a, Result<String, Error>> {
        Box::pin(self.ensure(environment, account))
    }

    fn image_name<'a>(&'a self, environment: &'a Environment) -> BoxFuture<'a, Result<String, Error>> {
        Box::pin(DockerHost::image_name(self, environment))
    }

    /// The container is not privileged : the code of an account runs in it, and must not reach this machine
    /// ([`host_config`]). It publishes the port of the agent on a port of this machine, unless its sandboxes are reached at
    /// their sockets alone, and reaches this machine as `host.docker.internal`.
    fn start<'a>(&'a self, start: &'a Start) -> BoxFuture<'a, Result<Started, Error>> {
        Box::pin(async move {
            let docker = &self.docker;
            let mut env = start.env.clone();
            env.push(format!("{}={}", agent::TOKEN_VARIABLE, start.token));
            // The folder of its socket, when this host gives its sandboxes one : bound into the container, where the
            // agent is told to listen in it.
            let mut binds = start.binds.clone();
            let folder = self.socket_folder(&start.name).await;
            if let Some(folder) = &folder {
                binds.push(format!("{}:{}", folder.display(), agent::SOCKET_FOLDER));
                env.push(format!("{}={}/{}", agent::SOCKET_VARIABLE, agent::SOCKET_FOLDER, agent::SOCKET_NAME));
            }
            let port = format!("{}/tcp", agent::PORT);
            let mut exposed = Document::new();
            exposed.insert(port.clone(), Document::new());
            let is_published = folder.is_none() || !self.only_sockets.load(std::sync::atomic::Ordering::Relaxed);
            let mut bindings = Document::new();
            if is_published {
                let host_port = start.port.map(|port| port.to_string()).unwrap_or_default();
                bindings.insert(port, vec![Bson::Document(doc! { "HostIp": "127.0.0.1", "HostPort": host_port })]);
            }
            let forget = |folder: Option<PathBuf>| async move {
                if let Some(folder) = folder {
                    let _ = tokio::fs::remove_dir_all(folder).await;
                }
            };
            let config = doc! {
                "Image": &start.image,
                "Env": env,
                "ExposedPorts": exposed,
                "HostConfig": host_config(binds, bindings, self.held_to(start.limits).await),
            };
            let id = match docker.run(&start.name, &config).await {
                // Something took the port since it was found free.
                Err(Error::Sandbox(message)) if start.port.is_some() && is_port_taken(&message) => {
                    forget(folder).await;
                    return Err(Error::PortTaken(start.port.unwrap_or_default()));
                }
                Err(error) => {
                    forget(folder).await;
                    return Err(error);
                }
                Ok(id) => id,
            };
            let ready = async {
                let deadline = tokio::time::Instant::now() + start.patience;
                while let (false, Some(folder)) = (is_published, &folder) {
                    if let Some(socket) = at_socket(folder, &start.token).await {
                        return Ok((start.port.unwrap_or_default(), None, Some(socket)));
                    }
                    if tokio::time::Instant::now() >= deadline {
                        // The folder is not one the two share : the next sandboxes are reached by their ports.
                        self.only_sockets.store(false, std::sync::atomic::Ordering::Relaxed);
                        tracing::warn!(folder = %folder.display(), "a sandbox did not answer at its socket : the ports of the next ones are published");
                        return Err(Error::Sandbox("the sandbox did not answer at its socket in time".to_owned()));
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                let (port, own) = docker.published(&id, agent::PORT).await?;
                // The port takes connections before the agent listens behind it : the agent is asked itself.
                loop {
                    if agent::is_up(("127.0.0.1", port), Some(&start.token)).await {
                        // (The agent listens at its socket before it listens on its port.)
                        let socket = match &folder {
                            Some(folder) => at_socket(folder, &start.token).await,
                            None => None,
                        };
                        return Ok((port, direct(own, &start.token).await, socket));
                    }
                    if tokio::time::Instant::now() >= deadline {
                        return Err(Error::Sandbox("the sandbox did not answer in time".to_owned()));
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            };
            match ready.await {
                Ok((port, address, socket)) => {
                    match (folder, &socket) {
                        (Some(folder), Some(_)) => {
                            self.folders.lock().insert(id.clone(), folder);
                        }
                        // Its agent answers on its port and not at its socket : the folder is not one the two share.
                        // It is the same for every sandbox of this host : none is given a folder from now on.
                        (Some(folder), None) => {
                            if !self.no_sockets.swap(true, std::sync::atomic::Ordering::Relaxed) {
                                tracing::info!(folder = %folder.display(), "the sandboxes are reached by their addresses and ports : nothing answers at the socket of a sandbox in the folder it was given");
                            }
                            forget(Some(folder)).await;
                        }
                        (None, _) => {}
                    }
                    Ok(Started { id, port, address, socket })
                }
                Err(error) => {
                    let printed = docker.logs(&id).await;
                    docker.remove(&id).await;
                    forget(folder).await;
                    Err(Error::Sandbox(format!("{error}\n{printed}")))
                }
            }
        })
    }

    fn remove<'a>(&'a self, id: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.docker.remove(id).await;
            // The folder of its socket goes with it : found by the id of a sandbox this process started, and by the
            // name of one an earlier process left.
            let folder = self
                .folders
                .lock()
                .remove(id)
                .or_else(|| self.sockets.as_ref().map(|sockets| sockets.join(folder_name(id))));
            if let Some(folder) = folder {
                let _ = tokio::fs::remove_dir_all(folder).await;
            }
        })
    }

    fn names<'a>(&'a self, prefix: &'a str) -> BoxFuture<'a, Vec<String>> {
        Box::pin(async move {
            match self.docker.names_starting_with(prefix).await {
                Ok(names) => names,
                Err(error) => {
                    tracing::debug!(%error, "the containers of an earlier process could not be listed");
                    Vec::new()
                }
            }
        })
    }

    fn keep_images<'a>(&'a self, kept: &'a [String]) -> BoxFuture<'a, Vec<String>> {
        Box::pin(async move {
            let Ok(found) = self.docker.images_of(&self.repository).await else { return Vec::new() };
            let mut removed = Vec::new();
            for image in found.into_iter().filter(|image| !kept.contains(image)) {
                if self.docker.remove_image(&image).await {
                    tracing::info!(%image, "an image of the sandboxes nothing asks for any more was removed");
                    removed.push(image);
                }
            }
            removed
        })
    }

    fn remove_volume<'a>(&'a self, name: &'a str) -> BoxFuture<'a, bool> {
        Box::pin(self.docker.remove_volume(name))
    }

    fn core_kind<'a>(&'a self, environment: &'a Environment) -> BoxFuture<'a, Option<CoreKind>> {
        Box::pin(async move { self.core_of(environment).await.map(|core| core.kind) })
    }

    fn logs<'a>(&'a self, id: &'a str) -> BoxFuture<'a, String> {
        Box::pin(self.docker.logs(id))
    }
}

/// Whether this machine reaches its containers at their own addresses : not known until one was asked, then what
/// the first one answered. (Where Docker runs in a machine of its own, as on macOS and Windows, it does not : a
/// connection to such an address waits for nothing, and is tried once.)
static REACHES_CONTAINERS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(UNKNOWN);
const UNKNOWN: u8 = 0;
const REACHED: u8 = 1;
const NOT_REACHED: u8 = 2;
/// How long the agent of a sandbox may take to answer at its own address : it answered at the published port a
/// moment before.
const DIRECT_PATIENCE: Duration = Duration::from_millis(400);

/// The address of its own a sandbox is reached at, when its agent answers there : the frames of its runners then
/// pass through no proxy of a published port. `AM_SANDBOX_DIRECT=0` keeps every sandbox on its published port.
async fn direct(own: Option<std::net::IpAddr>, token: &str) -> Option<std::net::IpAddr> {
    use std::sync::atomic::Ordering;

    let own = own?;
    if REACHES_CONTAINERS.load(Ordering::Relaxed) == NOT_REACHED
        || std::env::var("AM_SANDBOX_DIRECT").is_ok_and(|direct| direct == "0")
    {
        return None;
    }
    let answers =
        matches!(tokio::time::timeout(DIRECT_PATIENCE, agent::is_up((own, agent::PORT), Some(token))).await, Ok(true));
    // What the first sandbox answered holds for the others : a machine which does not reach its containers is not
    // asked again, one which does asks each of them.
    let _ = REACHES_CONTAINERS.compare_exchange(
        UNKNOWN,
        if answers { REACHED } else { NOT_REACHED },
        Ordering::Relaxed,
        Ordering::Relaxed,
    );
    if !answers {
        tracing::debug!(%own, "a sandbox does not answer at its own address : its published port is the way");
    }
    answers.then_some(own)
}

/// The longest path a Unix socket of this machine may have, in bytes : the room the address of such a socket has
/// is 108 bytes on Linux and 104 on macOS, the end of the text included.
pub const MOST_OF_A_SOCKET_PATH: usize = 100;

/// The name of the folder of the socket of a sandbox, below the folder of the sockets : short, and the same for the
/// same sandbox whoever asks (the process which started it, or a later one which removes what it left).
pub(crate) fn folder_name(sandbox: &str) -> String {
    let mut hash = Fnv::default();
    hash.add(sandbox.as_bytes());
    format!("{:016x}", hash.value())
}

/// How long a folder of a socket has to have been left alone before it can be one nobody uses : a sandbox which is
/// starting has its folder before its agent listens in it.
const LEFT_ALONE: Duration = Duration::from_secs(600);

/// Takes away the folders of sockets nobody uses any more : the ones an earlier process left behind without
/// removing its sandboxes (the sandboxes it left are removed with their folders : [`Host::remove`]). A folder is
/// one of those when nothing was made or removed in it for `left_alone`, and nothing answers at the socket in it :
/// the folder of a sandbox which runs, whoever started it (another server of this machine may share the folder of
/// the sockets), has an agent which listens there, and is never touched.
fn sweep(sockets: &Path, left_alone: Duration) {
    let Ok(left) = std::fs::read_dir(sockets) else { return };
    for entry in left.flatten() {
        let path = entry.path();
        // (What is no folder is not of the sandboxes : it is left alone, and so is what a link leads to.)
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let alone_for =
            entry.metadata().and_then(|folder| folder.modified()).ok().and_then(|changed| changed.elapsed().ok());
        if alone_for.is_some_and(|alone_for| alone_for >= left_alone) && !listens(&path.join(agent::SOCKET_NAME)) {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

/// Whether something listens at a Unix socket.
#[cfg(unix)]
fn listens(socket: &Path) -> bool {
    std::os::unix::net::UnixStream::connect(socket).is_ok()
}

#[cfg(not(unix))]
fn listens(_socket: &Path) -> bool {
    false
}

/// Makes the folder of the socket of one sandbox, empty and for the user of this process alone : who can reach the
/// folder can connect to the socket in it.
fn make_own(folder: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(folder) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder.create(folder)
}

/// The socket of a sandbox in the folder it was given, when its agent answers there : the folder is one of this
/// machine and of the container both. `None` : the address and the port of the sandbox are the way.
async fn at_socket(folder: &Path, token: &str) -> Option<PathBuf> {
    #[cfg(unix)]
    {
        let socket = folder.join(agent::SOCKET_NAME);
        if matches!(tokio::time::timeout(DIRECT_PATIENCE, agent::is_up_at(&socket, Some(token))).await, Ok(true)) {
            return Some(socket);
        }
        tracing::debug!(socket = %socket.display(), "a sandbox does not answer at its socket : its address and its port are the way");
    }
    #[cfg(not(unix))]
    let _ = (folder, token);
    None
}

/// The most processes and threads a sandbox may hold : far more than a runner starts, so a fork bomb in the code of
/// an account stops here and not at the limits of this machine.
const MOST_PROCESSES: i64 = 4096;

/// What a sandbox may do on this machine, and the only place which says it : every container API Maker makes for an account
/// has these. The code of accounts runs in it, so it gets no devices of this machine, none of its networks, processes or
/// memory, and only the capabilities a runner needs to work as root in its own folders and to stop its own processes.
///
/// `no-new-privileges` keeps a program from gaining rights through the set-user-id bit, and Docker's default seccomp
/// profile stays on. When the machine has no memory left, Linux ends a sandbox and not a database (`OomScoreAdj`).
/// `limits` : the most memory (without more of it as swap) and the most processors it may take, and its shared memory.
fn host_config(binds: Vec<String>, bindings: Document, limits: crate::house::Limits) -> Document {
    let bytes = |limit: Option<u64>| limit.and_then(|limit| i64::try_from(limit).ok()).unwrap_or(0);
    let memory = bytes(limits.memory);
    #[expect(clippy::cast_possible_truncation, reason = "a few processors, in billionths")]
    let processors = limits.processors.filter(|count| *count > 0.0).map_or(0, |count| (count * 1e9).round() as i64);
    doc! {
        "Privileged": false,
        "CapDrop": ["ALL"],
        "CapAdd": ["CHOWN", "DAC_OVERRIDE", "FOWNER", "SETUID", "SETGID", "KILL"],
        "SecurityOpt": ["no-new-privileges"],
        "NetworkMode": "bridge",
        "RestartPolicy": { "Name": "no" },
        "OomScoreAdj": 700,
        "PidsLimit": MOST_PROCESSES,
        "Memory": memory,
        "MemorySwap": memory,
        "NanoCpus": processors,
        // (0 : what the engine gives a container by itself.)
        "ShmSize": bytes(limits.shared_memory),
        "Binds": binds,
        "PortBindings": bindings,
        "ExtraHosts": ["host.docker.internal:host-gateway"],
    }
}

/// Whether the engine of Docker refused a container because the port of this machine it asked for is taken.
fn is_port_taken(message: &str) -> bool {
    let message = message.to_ascii_lowercase();
    message.contains("port is already allocated") || message.contains("address already in use")
}

/// Opens the pipe to the runner of a runtime behind an agent.
///
/// # Errors
///
/// When nothing listens at the address, or the agent has no runner for the runtime.
pub async fn connect(
    address: impl tokio::net::ToSocketAddrs,
    runtime: &str,
    token: Option<&str>,
    patience: Duration,
    printed: Option<Printed>,
) -> Result<Link, Error> {
    let socket = TcpStream::connect(address).await.map_err(|error| Error::Start(error.to_string()))?;
    let _ = socket.set_nodelay(true);
    let (reader, writer) = socket.into_split();
    opened(reader, writer, runtime, token, patience, printed).await
}

/// Opens the pipe to the runner of a runtime behind an agent, through the Unix socket of its sandbox. `None` :
/// nothing answers at the socket, and the address or the port of the sandbox is the way. Once the agent took the
/// connection, what it says is what opening the pipe gives, as through its port.
#[cfg(unix)]
pub async fn connect_at(
    socket: &Path,
    runtime: &str,
    token: Option<&str>,
    patience: Duration,
    printed: Option<Printed>,
) -> Option<Result<Link, Error>> {
    let socket = tokio::net::UnixStream::connect(socket).await.ok()?;
    let (reader, writer) = socket.into_split();
    Some(opened(reader, writer, runtime, token, patience, printed).await)
}

/// Asks the agent a connection reached for the runner of a runtime, and opens the pipe to it.
async fn opened(
    reader: impl AsyncRead + Send + Unpin + 'static,
    mut writer: impl AsyncWrite + Send + Unpin + 'static,
    runtime: &str,
    token: Option<&str>,
    patience: Duration,
    printed: Option<Printed>,
) -> Result<Link, Error> {
    writer.write_all(&open_frame(runtime, token)).await.map_err(|error| Error::Start(error.to_string()))?;
    // An agent which can not serve the connection says so in place of the greeting of a runner.
    Link::open(Box::new(reader), Box::new(writer), runtime, patience, printed).await
}

/// A port of this machine nothing listens on right now.
///
/// # Errors
///
/// When the operating system gives none.
pub fn free_port() -> std::io::Result<u16> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    Ok(listener.local_addr()?.port())
}

/// The folder of this machine a path is in, for a bind of a container.
#[must_use]
pub fn bind(from: &Path, to: &str) -> String {
    format!("{}:{to}", from.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sandbox_is_not_privileged_and_keeps_few_capabilities() {
        let config = host_config(vec!["/a:/b".to_owned()], Document::new(), crate::house::Limits::default());
        assert_eq!(config.get_bool("Privileged").ok(), Some(false));
        assert_eq!(config.get_array("CapDrop").ok().map(Vec::len), Some(1));
        let capabilities = config.get_array("CapAdd").expect("capabilities");
        for reaches_the_machine in ["SYS_ADMIN", "SYS_MODULE", "SYS_RAWIO", "NET_ADMIN", "MKNOD", "SYS_PTRACE"] {
            assert!(!capabilities.contains(&Bson::String(reaches_the_machine.to_owned())), "{reaches_the_machine}");
        }
        for shares_with_the_machine in ["PidMode", "IpcMode", "UsernsMode", "Devices", "VolumesFrom"] {
            assert!(!config.contains_key(shares_with_the_machine), "{shares_with_the_machine}");
        }
        assert_eq!(config.get_str("NetworkMode").ok(), Some("bridge"));
        assert_eq!(config.get_i32("OomScoreAdj").ok(), Some(700));
        assert_eq!(config.get_i64("PidsLimit").ok(), Some(MOST_PROCESSES));
        assert_eq!((config.get_i64("Memory").ok(), config.get_i64("NanoCpus").ok()), (Some(0), Some(0)), "no limit");
        // The limits of a house : memory without more of it as swap, processors in billionths.
        let limits =
            crate::house::Limits { memory: Some(512 << 20), processors: Some(1.5), shared_memory: Some(1 << 30) };
        let limited = host_config(Vec::new(), Document::new(), limits);
        assert_eq!(limited.get_i64("Memory").ok(), Some(512 << 20));
        assert_eq!(limited.get_i64("MemorySwap").ok(), Some(512 << 20));
        assert_eq!(limited.get_i64("NanoCpus").ok(), Some(1_500_000_000));
        assert_eq!((config.get_i64("ShmSize").ok(), limited.get_i64("ShmSize").ok()), (Some(0), Some(1 << 30)));
        assert!(config.get_array("SecurityOpt").is_ok_and(|said| !said.is_empty()));
    }

    /// An account says the same for every server : a small one gives its sandboxes what it has.
    #[tokio::test]
    async fn a_sandbox_asks_for_no_more_processors_than_the_engine_has() {
        let supply = Supply {
            named: None,
            beside: None,
            cache: std::env::temp_dir().join("am-sandbox-test-agent"),
            builder: String::new(),
        };
        let host = DockerHost::new(Docker::local(), "am/sandbox-test", supply, None);
        host.processors.set(4.0).expect("said once");
        let asks = async |processors: Option<f64>| {
            host.held_to(crate::house::Limits { processors, ..crate::house::Limits::default() }).await.processors
        };
        assert_eq!((asks(None).await, asks(Some(0.5)).await, asks(Some(3.5)).await), (None, Some(0.5), Some(3.5)));
        assert_eq!((asks(Some(4.0)).await, asks(Some(64.0)).await), (None, None), "all of them is no limit");
    }

    #[test]
    fn a_build_which_lost_a_layer_of_its_cache_is_told_from_one_which_failed() {
        for said in [
            "the image 'a:1' could not be built : failed to get digest sha256:cd72: open /var/lib/docker/image/overlay2/imagedb/content/sha256/cd72: no such file or directory",
            "the image 'a:1' could not be built : No such image: sha256:cd72",
            "the image 'a:1' could not be built : failed to get layer sha256:cd72: layer does not exist",
        ] {
            assert!(lost_what_it_reused(said), "{said}");
        }
        for said in [
            "the image 'a:1' could not be built : The command '/bin/sh -c npm install' returned a non-zero code: 1",
            "the image 'a:1' could not be built : No such image: node:22-slim",
            "the image 'a:1' could not be built : no space left on device",
        ] {
            assert!(!lost_what_it_reused(said), "{said}");
        }
    }

    #[test]
    fn the_engine_dockers_host_names_comes_first() {
        #[cfg(unix)]
        {
            assert_eq!(
                endpoint_of("unix:///Users/me/.orbstack/run/docker.sock", false),
                Some(Endpoint::Socket(PathBuf::from("/Users/me/.orbstack/run/docker.sock")))
            );
            assert_eq!(endpoint_of("npipe:////./pipe/docker_engine", false), None);
        }
        #[cfg(windows)]
        {
            assert_eq!(
                endpoint_of("npipe:////./pipe/docker_engine", false),
                Some(Endpoint::Pipe(r"\\.\pipe\docker_engine".to_owned()))
            );
            assert_eq!(endpoint_of("unix:///var/run/docker.sock", false), None);
        }
        assert_eq!(endpoint_of(" tcp://10.0.0.5:2375/ ", false), Some(Endpoint::Tcp("10.0.0.5:2375".to_owned())));
        assert_eq!(endpoint_of("tcp://10.0.0.5:2376", true), None, "TLS is not spoken : the engine of the system then");
        for nothing in ["", "ssh://me@host", "unix://", "10.0.0.5:2375"] {
            assert_eq!(endpoint_of(nothing, false), None, "{nothing}");
        }
    }

    #[test]
    fn the_engine_is_found_where_the_system_has_it() {
        #[cfg(all(unix, not(target_os = "macos")))]
        assert_eq!(Docker::of_the_system().endpoint(), &Endpoint::Socket(PathBuf::from(DEFAULT_SOCKET)));
        #[cfg(target_os = "macos")]
        {
            let home = std::env::temp_dir().join(format!("am-docker-home-{}", std::process::id()));
            let missing = home.join("missing.sock");
            assert_eq!(
                Docker::socket_of_macos(&missing, Some(&home)),
                missing,
                "nothing answers : the default is named"
            );
            std::fs::create_dir_all(home.join(".colima/default")).expect("made");
            std::fs::write(home.join(".colima/default/docker.sock"), "").expect("written");
            assert_eq!(Docker::socket_of_macos(&missing, Some(&home)), home.join(".colima/default/docker.sock"));
            let there = home.join("docker.sock");
            std::fs::write(&there, "").expect("written");
            assert_eq!(Docker::socket_of_macos(&there, Some(&home)), there, "the default socket first");
            std::fs::remove_dir_all(&home).expect("removed");
            assert!(matches!(Docker::of_the_system().endpoint(), Endpoint::Socket(_)));
        }
        #[cfg(windows)]
        assert_eq!(Docker::of_the_system().endpoint(), &Endpoint::Pipe(DEFAULT_PIPE.to_owned()));
    }

    #[test]
    fn an_archive_is_blocks_of_512_bytes_with_a_checked_header_per_file() {
        let archive = tar(&[("Dockerfile", b"FROM scratch\n", 0o644), ("agent", &[7_u8; 600], 0o755)]);
        // A header and one block for the first file, a header and two blocks for the second, two empty blocks.
        assert_eq!(archive.len(), 512 * (2 + 3 + 2));
        assert_eq!(&archive[..10], b"Dockerfile");
        assert_eq!(&archive[100..107], b"0000644");
        assert_eq!(&archive[124..135], b"00000000015");
        assert_eq!(&archive[257..262], b"ustar");
        assert_eq!(&archive[512..525], b"FROM scratch\n");
        assert_eq!(&archive[1024..1029], b"agent");
        assert_eq!(&archive[1024 + 100..1024 + 107], b"0000755");
        // The checksum of a header is the sum of its bytes, with the checksum itself counted as spaces.
        let header = &archive[..512];
        let stored = u32::from_str_radix(std::str::from_utf8(&header[148..154]).expect("digits"), 8).expect("octal");
        let sum: u32 = header
            .iter()
            .enumerate()
            .map(|(at, byte)| if (148..156).contains(&at) { 32 } else { u32::from(*byte) })
            .sum();
        assert_eq!(stored, sum);
        assert!(archive[archive.len() - 1024..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn a_file_is_read_back_from_the_archive_the_engine_answers() {
        let archive = tar(&[("installed", b"requests 2.25.0\n".as_slice(), 0o644), ("other", b"x".as_slice(), 0o644)]);
        assert_eq!(first_file(&archive).as_deref(), Some(b"requests 2.25.0\n".as_slice()));
        // A folder first (the engine answers a folder as its entries) : the file after it is the one.
        let mut folder = tar(&[("opt/", b"".as_slice(), 0o755)]);
        folder.truncate(512);
        folder[156] = b'5';
        folder.extend(tar(&[("opt/installed", b"abc".as_slice(), 0o644)]));
        assert_eq!(first_file(&folder).as_deref(), Some(b"abc".as_slice()));
        // An empty file is a file ; nothing, or an archive cut short, is none.
        assert_eq!(first_file(&tar(&[("installed", b"".as_slice(), 0o644)])).as_deref(), Some(b"".as_slice()));
        assert_eq!(first_file(&[]), None);
        assert_eq!(first_file(&[0_u8; 1024]), None);
        assert_eq!(first_file(&archive[..520]), None);
    }

    #[test]
    fn the_folder_of_the_socket_of_a_sandbox_is_short_and_its_own() {
        // By the name of the sandbox : the same folder whoever asks, another one for another sandbox.
        let name = folder_name("AM____38246____608ea15e890e0c4d20101a4d____node____1");
        assert!(name.len() == 16 && name.bytes().all(|digit| digit.is_ascii_hexdigit()), "{name}");
        assert_eq!(name, folder_name("AM____38246____608ea15e890e0c4d20101a4d____node____1"));
        assert_ne!(name, folder_name("AM____38246____608ea15e890e0c4d20101a4d____node____2"));
        // Made empty, whatever an earlier sandbox of the same name left there, and for the user of this process alone.
        // (A short name : the path of a socket has little room.)
        let sockets = std::env::temp_dir().join(format!("am-l-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]));
        let folder = sockets.join(&name);
        make_own(&folder).expect("a folder");
        std::fs::write(folder.join(agent::SOCKET_NAME), b"left").expect("a file");
        make_own(&folder).expect("the folder anew");
        assert_eq!(std::fs::read_dir(&folder).expect("the folder").count(), 0);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(std::fs::metadata(&folder).expect("the folder").permissions().mode() & 0o777, 0o700);
        }
        // What nobody uses any more goes before the first sandbox gets its folder : a folder which was left alone
        // for long enough and at whose socket nothing answers. Nothing else : not a folder of just now (a sandbox
        // which starts), not a file, and never a folder in which an agent listens, however old it is.
        std::fs::write(sockets.join("a file"), b"not of a sandbox").expect("a file");
        std::fs::write(folder.join(agent::SOCKET_NAME), b"left").expect("a file");
        #[cfg(unix)]
        let in_use = {
            let in_use = sockets.join(folder_name("a sandbox which runs"));
            make_own(&in_use).expect("a folder");
            let listener = std::os::unix::net::UnixListener::bind(in_use.join(agent::SOCKET_NAME)).expect("a socket");
            (in_use, listener)
        };
        sweep(&sockets, Duration::from_secs(3600));
        assert!(folder.exists(), "a folder of just now is left alone");
        sweep(&sockets, Duration::ZERO);
        assert!(!folder.exists() && sockets.join("a file").exists());
        #[cfg(unix)]
        {
            assert!(in_use.0.exists(), "the folder of a sandbox which runs is never taken away");
            drop(in_use.1);
            sweep(&sockets, Duration::ZERO);
            assert!(!in_use.0.exists(), "nothing listens there any more");
        }
        // (A folder of sockets which is not there is none to sweep.)
        sweep(&sockets.join("nowhere"), Duration::ZERO);
        let _ = std::fs::remove_dir_all(&sockets);
    }

    /// Nobody waits for a build any more (it took too long, whoever asked is gone) : its connection is closed, which is how the
    /// engine hears of it. Before it answered, and while it says what each step printed.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_request_which_is_given_up_closes_its_connection() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        for says in ["", "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n5\r\nstep1\r\n"] {
            let folder = tempfile::Builder::new().prefix("am-g").tempdir_in("/tmp").expect("a folder");
            let listener = tokio::net::UnixListener::bind(folder.path().join("d.sock")).expect("a socket");
            let engine = Docker { endpoint: Endpoint::Socket(folder.path().join("d.sock")) };
            let heard = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.expect("a request");
                let mut read = vec![0_u8; 64 * 1024];
                let count = stream.read(&mut read).await.expect("a request");
                stream.write_all(says.as_bytes()).await.expect("said");
                // It goes on for as long as the connection is open.
                while stream.read(&mut read[count..]).await.is_ok_and(|more| more > 0) {}
                String::from_utf8_lossy(&read[..count]).into_owned()
            });
            let files: [(&str, &[u8], u32); 1] = [("Dockerfile", b"FROM scratch", 0o644)];
            let built = tokio::time::timeout(Duration::from_millis(300), engine.build("am/given-up:1", &files)).await;
            assert!(built.is_err(), "it never ends");
            let heard = tokio::time::timeout(Duration::from_secs(5), heard).await.expect("the connection is closed");
            assert!(heard.expect("heard").starts_with("POST /build?t=am"), "{says}");
        }
    }

    /// A tiny engine of Docker, at a socket : it notes what is asked of it, and runs one agent for each container, in the
    /// folder it was given when `shares` says that it sees the same folders as this machine.
    #[cfg(unix)]
    struct Engine {
        folder: tempfile::TempDir,
        asked: Arc<parking_lot::Mutex<Vec<(String, String)>>>,
    }

    #[cfg(unix)]
    impl Engine {
        async fn start(shares: bool) -> Self {
            use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
            let folder = tempfile::Builder::new().prefix("am-e").tempdir_in("/tmp").expect("a folder");
            let listener = tokio::net::UnixListener::bind(folder.path().join("d.sock")).expect("a socket");
            let asked = Arc::new(parking_lot::Mutex::new(Vec::new()));
            let noted = Arc::clone(&asked);
            tokio::spawn(async move {
                while let Ok((mut stream, _)) = listener.accept().await {
                    let noted = Arc::clone(&noted);
                    tokio::spawn(async move {
                        let mut read = Vec::new();
                        let mut piece = [0_u8; 8192];
                        loop {
                            let end = read.windows(4).position(|part| part == b"\r\n\r\n");
                            let head = end.map(|end| String::from_utf8_lossy(&read[..end]).into_owned());
                            let length = head.as_deref().map_or(0, |head| {
                                let line = head.lines().find(|line| line.to_lowercase().starts_with("content-length:"));
                                line.and_then(|line| line.split(':').nth(1)?.trim().parse::<usize>().ok()).unwrap_or(0)
                            });
                            if end.is_some_and(|end| read.len() >= end + 4 + length) {
                                break;
                            }
                            match stream.read(&mut piece).await {
                                Ok(count) if count > 0 => read.extend_from_slice(&piece[..count]),
                                _ => return,
                            }
                        }
                        let text = String::from_utf8_lossy(&read).into_owned();
                        let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
                        let line = head.lines().next().unwrap_or_default().to_owned();
                        noted.lock().push((line.clone(), body.to_owned()));
                        if line.contains("/containers/create") && shares {
                            let given = body.split('"').find_map(|part| {
                                part.strip_suffix(&format!(":{}", agent::SOCKET_FOLDER)).map(PathBuf::from)
                            });
                            if let Some(given) = given {
                                tokio::spawn(listens_as_an_agent(given.join(agent::SOCKET_NAME)));
                            }
                        }
                        let (status, said) = match &line {
                            line if line.contains("/containers/create") => ("201 Created", r#"{"Id":"abc"}"#),
                            line if line.contains("/start") => ("204 No Content", ""),
                            line if line.contains("/json") => ("200 OK", r#"{"NetworkSettings":{"Ports":{}}}"#),
                            _ => ("200 OK", "{}"),
                        };
                        let length = said.len();
                        let answer =
                            format!("HTTP/1.1 {status}\r\ncontent-length: {length}\r\nconnection: close\r\n\r\n{said}");
                        let _ = stream.write_all(answer.as_bytes()).await;
                    });
                }
            });
            Self { folder, asked }
        }

        fn host(&self) -> DockerHost {
            let engine = Docker { endpoint: Endpoint::Socket(self.folder.path().join("d.sock")) };
            let supply =
                Supply { named: None, beside: None, cache: self.folder.path().join("agent"), builder: String::new() };
            DockerHost::new(engine, "am/sandbox-test", supply, None).with_sockets(self.folder.path().join("l"))
        }

        fn created(&self) -> Vec<String> {
            let asked = self.asked.lock();
            asked.iter().filter(|(line, _)| line.contains("/containers/create")).map(|(_, body)| body.clone()).collect()
        }
    }

    /// Answers at a socket as an agent does which is asked whether it is there, some moments after its container started.
    #[cfg(unix)]
    async fn listens_as_an_agent(socket: PathBuf) {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        tokio::time::sleep(Duration::from_millis(60)).await;
        let listener = tokio::net::UnixListener::bind(socket).expect("a socket");
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut asked = [0_u8; 512];
            let _ = stream.read(&mut asked).await;
            let length = u32::try_from(am_agent::PONG.len()).unwrap_or_default();
            let _ = stream.write_all(&[&length.to_be_bytes()[..], am_agent::PONG].concat()).await;
        }
    }

    /// One which is reached at its socket alone has no port on this machine, and what publishes one is not started. When its
    /// folder is none the containers see after all, the next one gets its port again.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_sandbox_which_is_reached_at_its_socket_alone_publishes_no_port() {
        let start = Start {
            name: "AM____38246____user____40000____608ea15e890e0c4d20101a4d".to_owned(),
            image: "am/sandbox-test:0f".to_owned(),
            env: Vec::new(),
            binds: Vec::new(),
            port: Some(40000),
            token: "a token".to_owned(),
            patience: Duration::from_millis(900),
            limits: crate::house::Limits::default(),
        };
        let engine = Engine::start(true).await;
        let host = engine.host().without_ports();
        let started = Host::start(&host, &start).await.expect("started");
        assert_eq!((started.port, started.address), (40000, None));
        assert!(started.socket.as_ref().is_some_and(|socket| socket.ends_with(agent::SOCKET_NAME)), "{started:?}");
        let created = engine.created();
        assert!(created.len() == 1 && created[0].contains(r#""PortBindings":{}"#), "{created:?}");
        assert!(!engine.asked.lock().iter().any(|(line, _)| line.contains("/json")), "Nobody asks for its port.");
        // The containers do not see the folder : this start fails, and says why ; the next one asks for a port.
        let engine = Engine::start(false).await;
        let host = engine.host().without_ports();
        let failed = Host::start(&host, &start).await.expect_err("nothing answers");
        assert!(failed.to_string().contains("did not answer at its socket"), "{failed}");
        let _ = Host::start(&host, &start).await.expect_err("nothing answers there either");
        assert!(engine.created()[1].contains(r#""HostIp":"127.0.0.1""#), "{:?}", engine.created());
        // Nobody said that the folder is shared : the port is published as always.
        let engine = Engine::start(true).await;
        let _ = Host::start(&engine.host(), &start).await.expect_err("this engine publishes nothing");
        assert!(engine.created()[0].contains(r#""HostIp":"127.0.0.1""#), "{:?}", engine.created());
        // A host without a folder has nothing but the port.
        let host =
            DockerHost::new(Docker { endpoint: Endpoint::Tcp("127.0.0.1:1".to_owned()) }, "x", Supply::default(), None);
        assert!(!host.without_ports().only_sockets.load(std::sync::atomic::Ordering::Relaxed));
    }

    #[test]
    fn a_folder_whose_sockets_would_have_too_long_a_path_gives_none() {
        let host = |folder: PathBuf| {
            let supply = Supply {
                named: None,
                beside: None,
                cache: std::env::temp_dir().join("am-sandbox-test-agent"),
                builder: String::new(),
            };
            DockerHost::new(Docker::local(), "am/sandbox-test", supply, None).with_sockets(folder)
        };
        // The folder, a folder of sixteen letters for the sandbox, and the socket in it : within what a path of a
        // Unix socket holds.
        assert_eq!(
            host(PathBuf::from("/tmp/api-maker/links-38246")).sockets,
            Some(PathBuf::from("/tmp/api-maker/links-38246"))
        );
        let longest = MOST_OF_A_SOCKET_PATH - 1 - 16 - 1 - agent::SOCKET_NAME.len();
        assert!(host(PathBuf::from(format!("/{}", "x".repeat(longest - 1)))).sockets.is_some());
        assert_eq!(host(PathBuf::from(format!("/{}", "x".repeat(longest)))).sockets, None);
    }

    #[test]
    fn the_log_of_a_build_keeps_its_end() {
        let short = vec!["Step 1/3\n".to_owned(), "Step 2/3\n".to_owned()];
        assert_eq!(last_lines(&short), "Step 1/3\nStep 2/3\n");
        let long: Vec<String> = (0..20_000).map(|line| format!("line {line}\n")).collect();
        let kept = last_lines(&long);
        assert!(kept.len() <= MOST_BUILD_LOG + 10);
        assert!(kept.starts_with("…\n") && kept.ends_with("line 19999\n"));
    }

    #[test]
    fn parts_of_paths_are_escaped() {
        assert_eq!(escaped("am/sandbox:0f"), "am%2Fsandbox%3A0f");
        assert_eq!(escaped(r#"{"name":["^/AM"]}"#), "%7B%22name%22%3A%5B%22%5E%2FAM%22%5D%7D");
    }

    /// A core is kept by its file and its name, not its bytes : they are read again for a build, the same while the
    /// file is what was read, an error once it was replaced. A link moved to another version later does not change
    /// the file (`current` of an installation updated from the admin panel, which runs on until it is started again).
    #[tokio::test]
    async fn a_kept_core_is_read_again_as_it_was_read() {
        let folder = std::env::temp_dir().join(format!("am-kept-core-{}", uuid::Uuid::new_v4().simple()));
        let library = |version: &str| format!("the library of {version}").into_bytes();
        for version in ["v1", "v2"] {
            std::fs::create_dir_all(folder.join(version)).expect("a folder");
            std::fs::write(folder.join(version).join("am_agent.node"), library(version)).expect("written");
        }
        let core = |bytes: Vec<u8>| Core { digest: agent::digest_of(&bytes), bytes: Arc::new(bytes) };

        let kept = KeptCore::of(&folder.join("v1/am_agent.node"), core(library("v1"))).await;
        assert_eq!(kept.read_again().await.expect("read again"), library("v1"));
        std::fs::write(folder.join("v1/am_agent.node"), library("v3")).expect("written");
        let changed = kept.read_again().await;
        assert!(matches!(&changed, Err(Error::Sandbox(said)) if said.contains("changed since")), "{changed:?}");
        std::fs::remove_file(folder.join("v1/am_agent.node")).expect("removed");
        let gone = kept.read_again().await;
        assert!(matches!(&gone, Err(Error::Sandbox(said)) if said.contains("could not be read again")), "{gone:?}");

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(folder.join("v2"), folder.join("current")).expect("a link");
            let kept = KeptCore::of(&folder.join("current/am_agent.node"), core(library("v2"))).await;
            std::fs::write(folder.join("v1/am_agent.node"), library("v1")).expect("written");
            std::fs::remove_file(folder.join("current")).expect("the link removed");
            std::os::unix::fs::symlink(folder.join("v1"), folder.join("current")).expect("the link moved");
            assert_eq!(kept.read_again().await.expect("read again"), library("v2"));
        }
        let _ = std::fs::remove_dir_all(&folder);
    }
}
