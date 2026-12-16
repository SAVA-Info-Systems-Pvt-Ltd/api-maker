//! A remote over smart HTTP (protocol version 1), as isomorphic-git talks to it : the refs it advertises, a
//! clone of one branch to a depth, and a push of a branch.

use std::collections::{BTreeMap, HashMap};
use std::future::Future;

use base64::Engine as _;

use crate::oid::Oid;
use crate::pack::{self, Object};
use crate::pkt::{self, Pkt};
use crate::repo::Repo;
use crate::{Error, Result};

/// The agent isomorphic-git names in its capabilities.
const AGENT: &str = "agent=git/isomorphic-git@1.25.3";

/// A request of the transport.
#[derive(Debug, Clone)]
pub struct Request {
    /// `GET` or `POST`.
    pub method: &'static str,
    /// The address.
    pub url: String,
    /// The headers, by their names in small letters.
    pub headers: Vec<(String, String)>,
    /// The body.
    pub body: Vec<u8>,
}

/// What the transport was answered.
#[derive(Debug, Clone)]
pub struct Response {
    /// The status.
    pub status: u16,
    /// The text of the status (`Not Found`).
    pub status_text: String,
    /// The headers.
    pub headers: Vec<(String, String)>,
    /// The whole body.
    pub body: Vec<u8>,
}

impl Response {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }
}

/// The HTTP of the caller.
pub trait Http: Sync {
    /// Sends a request and reads its whole answer.
    fn send(&self, request: Request) -> impl Future<Output = std::result::Result<Response, String>> + Send;
}

/// A remote : its address without credentials, and the basic authorization they make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    /// The address, without credentials.
    pub url: String,
    /// `Basic …` of the credentials of the address.
    pub authorization: Option<String>,
}

impl Remote {
    /// The remote of an address which may carry credentials (`extractAuthFromUrl`) : `https://user:token@host/x.git`
    /// is the address without them and a basic authorization of `user:token`, as written (not decoded). A password
    /// with a `:` keeps what comes before it.
    #[must_use]
    pub fn of(url: &str) -> Self {
        let scheme_end = if url.starts_with("https://") {
            8
        } else if url.starts_with("http://") {
            7
        } else {
            return Self { url: url.to_owned(), authorization: None };
        };
        let rest = &url[scheme_end..];
        // `^https?:\/\/([^/]+)@` : the part before the last `@` which comes before the first `/`.
        let host_end = rest.find('/').unwrap_or(rest.len());
        let Some(at) = rest[..host_end].rfind('@') else { return Self { url: url.to_owned(), authorization: None } };
        let userpass = &rest[..at];
        let mut parts = userpass.split(':');
        let username = parts.next().unwrap_or_default();
        let password = parts.next().unwrap_or_default();
        // `url.replace(`${userpass}@`, '')` : the first place it is.
        let url = url.replacen(&format!("{userpass}@"), "", 1);
        let authorization = (!username.is_empty() || !password.is_empty()).then(|| {
            format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{username}:{password}")))
        });
        Self { url, authorization }
    }

    fn headers(&self) -> Vec<(String, String)> {
        let mut headers = vec![("user-agent".to_owned(), "git/isomorphic-git@1.25.3".to_owned())];
        if let Some(authorization) = &self.authorization {
            headers.push(("authorization".to_owned(), authorization.clone()));
        }
        headers
    }
}

/// What a remote advertises for a service : its refs (by their full names, `HEAD` among them) and capabilities.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Discovered {
    /// The refs by their full names.
    pub refs: BTreeMap<String, Oid>,
    /// What the remote does (`shallow`, `side-band-64k`, `symref=HEAD:refs/heads/main`).
    pub capabilities: Vec<String>,
}

impl Discovered {
    fn has(&self, capability: &str) -> bool {
        self.capabilities.iter().any(|known| known == capability)
    }

    /// Of `wanted`, the capabilities the remote has (`filterCapabilities` : by name, before any `=`).
    fn filter(&self, wanted: &[&str]) -> Vec<String> {
        let names: Vec<&str> =
            self.capabilities.iter().map(|known| known.split('=').next().unwrap_or_default()).collect();
        wanted
            .iter()
            .filter(|want| names.contains(&want.split('=').next().unwrap_or_default()))
            .map(|want| (*want).to_owned())
            .collect()
    }
}

async fn send(http: &impl Http, request: Request) -> Result<Response> {
    http.send(request).await.map_err(Error::Transport)
}

/// The refs of a remote for a service (`GitRemoteHTTP.discover`).
///
/// # Errors
///
/// What isomorphic-git throws : `HttpError` for a status which is not 200, and the errors of an answer which is
/// not an advertisement.
pub async fn discover(http: &impl Http, remote: &Remote, service: &str) -> Result<Discovered> {
    let request = Request {
        method: "GET",
        url: format!("{}/info/refs?service={service}", remote.url),
        headers: remote.headers(),
        body: Vec::new(),
    };
    let response = send(http, request).await?;
    if response.status != 200 {
        return Err(Error::Http {
            status: response.status,
            status_text: response.status_text,
            body: String::from_utf8_lossy(&response.body).into_owned(),
        });
    }
    let advertised = response.header("content-type") == Some(&format!("application/x-{service}-advertisement"));
    match parse_advertisement(&response.body, service) {
        Ok(discovered) => Ok(discovered),
        Err(error) if advertised => Err(error),
        // What is no advertisement : a dumb server, or a page of HTML at a wrong address.
        Err(_) => {
            let text = String::from_utf8_lossy(&response.body).into_owned();
            let preview: String = text.chars().take(128).collect();
            Err(Error::SmartHttp(preview))
        }
    }
}

/// `parseRefsAdResponse` of protocol version 1.
fn parse_advertisement(body: &[u8], service: &str) -> Result<Discovered> {
    let mut reader = pkt::Reader::new(body);
    let mut line = None;
    while let Some(next) = reader.next_pkt()? {
        if let Pkt::Data(data) = next {
            line = Some(data);
            break;
        }
    }
    let Some(first) = line else { return Err(Error::EmptyResponse) };
    let first = pkt::text(first);
    if first != format!("# service={service}") {
        return Err(Error::Parse { expected: format!("# service={service}\\n"), received: format!("{first}\n") });
    }
    let mut discovered = Discovered::default();
    let mut first_ref = true;
    while let Some(next) = reader.next_pkt()? {
        let Pkt::Data(data) = next else { continue };
        let mut text = pkt::text(data);
        if first_ref {
            first_ref = false;
            let (refs, capabilities) = text
                .split_once('\0')
                .ok_or_else(|| Error::Parse { expected: "\\x00".to_owned(), received: text.clone() })?;
            discovered.capabilities =
                capabilities.split(' ').filter(|capability| !capability.is_empty()).map(str::to_owned).collect();
            text = refs.to_owned();
        }
        let (oid, name) =
            text.split_once(' ').ok_or_else(|| Error::Parse { expected: " ".to_owned(), received: text.clone() })?;
        let oid = Oid::parse(oid)
            .ok_or_else(|| Error::Corrupt(format!("Expected a 40-char hex object id but saw \"{oid}\".")))?;
        discovered.refs.insert(name.to_owned(), oid);
    }
    Ok(discovered)
}

/// The full name of a ref of the remote (`refpaths` searched in their order : `x`, `refs/x`, `refs/tags/x`,
/// `refs/heads/x`, `refs/remotes/x`, `refs/remotes/x/HEAD`).
fn resolve<'a>(refs: &'a BTreeMap<String, Oid>, name: &str) -> Option<(String, &'a Oid)> {
    let candidates = [
        name.to_owned(),
        format!("refs/{name}"),
        format!("refs/tags/{name}"),
        format!("refs/heads/{name}"),
        format!("refs/remotes/{name}"),
        format!("refs/remotes/{name}/HEAD"),
    ];
    candidates.into_iter().find_map(|candidate| refs.get(&candidate).map(|oid| (candidate, oid)))
}

/// The branches of a remote (`listServerRefs` of `refs/heads/`), sorted, without `HEAD`.
///
/// # Errors
///
/// What [`discover`] throws.
pub async fn branches(http: &impl Http, remote: &Remote) -> Result<Vec<String>> {
    let discovered = discover(http, remote, "git-upload-pack").await?;
    let mut names: Vec<String> = discovered
        .refs
        .keys()
        .filter_map(|name| name.strip_prefix("refs/heads/"))
        .filter(|name| *name != "HEAD")
        .map(str::to_owned)
        .collect();
    names.sort();
    Ok(names)
}

/// Clones one branch of a remote, `depth` commits deep (`git.clone` with `singleBranch`, `noTags`). A remote
/// without refs gives an empty repository; `branch` `None` takes what `HEAD` is.
///
/// # Errors
///
/// What isomorphic-git throws : the errors of [`discover`], `Could not find <branch>.` for a branch which is not
/// there, `RemoteCapabilityError` for a depth the remote can not cut at, and what the remote sends on its band of
/// errors.
pub async fn clone(http: &impl Http, remote: &Remote, branch: Option<&str>, depth: Option<u32>) -> Result<Repo> {
    let discovered = discover(http, remote, "git-upload-pack").await?;
    let mut repo = Repo::new();
    repo.remote_refs = discovered.refs.clone();
    // An empty repository : nothing to fetch.
    if discovered.refs.is_empty() {
        repo.branch = branch.map(str::to_owned);
        return Ok(repo);
    }
    if depth.is_some() && !discovered.has("shallow") {
        return Err(Error::RemoteCapability { capability: "shallow".to_owned(), parameter: "depth".to_owned() });
    }
    let wanted = branch.unwrap_or("HEAD");
    let Some((full_name, oid)) = resolve(&discovered.refs, wanted) else {
        return Err(Error::NotFound(wanted.to_owned()));
    };
    let oid = *oid;
    let capabilities = discovered.filter(&["multi_ack_detailed", "no-done", "side-band-64k", "ofs-delta", AGENT]);

    let mut body = pkt::encode(format!("want {oid} {}\n", capabilities.join(" ")).as_bytes());
    if let Some(depth) = depth {
        body.extend_from_slice(&pkt::encode(format!("deepen {depth}\n").as_bytes()));
    }
    body.extend_from_slice(pkt::FLUSH);
    body.extend_from_slice(&pkt::encode(b"done\n"));
    let response = post(http, remote, "git-upload-pack", body).await?;
    let (shallows, pack_bytes) = read_upload_pack(&response.body)?;
    let objects = pack::read(&pack_bytes, &|_| None)?;
    repo.add_objects(objects);
    repo.shallow.extend(shallows);
    repo.head = Some(oid);
    // `HEAD` : the branch it points to, when the remote said which (`symref=HEAD:refs/heads/main`).
    let name = if full_name == "HEAD" {
        discovered
            .capabilities
            .iter()
            .find_map(|capability| capability.strip_prefix("symref=HEAD:"))
            .map_or_else(|| "HEAD".to_owned(), str::to_owned)
    } else {
        full_name
    };
    repo.branch = Some(name.strip_prefix("refs/heads/").unwrap_or(&name).to_owned());
    if !repo.has(&oid) {
        return Err(Error::NotFound(oid.to_hex()));
    }
    Ok(repo)
}

/// What a fetch of a branch brought ([`fetch`]) : the commit of the branch, the objects the remote sent, and where the
/// history it sent is cut.
#[derive(Debug, Clone, Default)]
pub struct Fetched {
    /// The commit of the branch on the remote. `None` for a remote without refs (an empty repository).
    pub head: Option<Oid>,
    /// The branch, as the remote names it (`main`) : the one asked for, else the one `HEAD` points to.
    pub branch: String,
    /// The objects the remote sent. Empty when the repository has the commit of the branch already.
    pub objects: HashMap<Oid, Object>,
    /// The commits whose parents were not sent.
    pub shallow: Vec<Oid>,
    /// Commits which were cut before and whose parents came now.
    pub unshallow: Vec<Oid>,
    /// Every ref of the remote, by its full name.
    pub refs: BTreeMap<String, Oid>,
    /// The branch `HEAD` points to on the remote, when it says so.
    pub default_branch: Option<String>,
}

/// The branch `HEAD` points to, as the capabilities of an advertisement say it (`symref=HEAD:refs/heads/main`).
fn default_branch_of(discovered: &Discovered) -> Option<String> {
    discovered.default_branch()
}

impl Discovered {
    /// The branch `HEAD` points to, as the capabilities say it (`symref=HEAD:refs/heads/main` : `main`).
    #[must_use]
    pub fn default_branch(&self) -> Option<String> {
        self.capabilities
            .iter()
            .find_map(|capability| capability.strip_prefix("symref=HEAD:"))
            .map(|name| name.strip_prefix("refs/heads/").unwrap_or(name).to_owned())
    }

    /// The branches, sorted, by their names (`main`, `feature/x`), with their commits.
    #[must_use]
    pub fn branches(&self) -> Vec<(String, Oid)> {
        let mut branches: Vec<(String, Oid)> = self
            .refs
            .iter()
            .filter_map(|(name, oid)| name.strip_prefix("refs/heads/").map(|name| (name.to_owned(), *oid)))
            .filter(|(name, _)| name != "HEAD")
            .collect();
        branches.sort();
        branches
    }
}

/// Fetches a branch into a repository which has some of its objects already (`git fetch` of one branch) : the remote
/// sends what `haves` (commits the remote knows) do not reach. `shallow` are the commits of the repository whose
/// parents it does not have, `depth` cuts what comes that many commits deep. `known` answers whether the repository has
/// an object (and gives it : a delta of the pack may be against it) : a commit it has already is not fetched again.
///
/// `branch` `None` fetches what `HEAD` is.
///
/// # Errors
///
/// What [`clone`] throws : the errors of [`discover`], `Could not find <branch>.`, the band of errors of the remote.
pub async fn fetch(
    http: &impl Http,
    remote: &Remote,
    branch: Option<&str>,
    haves: &[Oid],
    shallow: &[Oid],
    depth: Option<u32>,
    known: &(dyn Fn(&Oid) -> Option<Object> + Sync),
) -> Result<Fetched> {
    let discovered = discover(http, remote, "git-upload-pack").await?;
    let default_branch = default_branch_of(&discovered);
    let mut fetched = Fetched {
        refs: discovered.refs.clone(),
        default_branch: default_branch.clone(),
        branch: branch.map(str::to_owned).or_else(|| default_branch.clone()).unwrap_or_default(),
        ..Fetched::default()
    };
    // An empty repository : nothing to fetch.
    if discovered.refs.is_empty() {
        return Ok(fetched);
    }
    let wanted = branch.unwrap_or("HEAD");
    let Some((full_name, oid)) = resolve(&discovered.refs, wanted) else {
        return Err(Error::NotFound(wanted.to_owned()));
    };
    let oid = *oid;
    fetched.head = Some(oid);
    if full_name != "HEAD" {
        fetched.branch = full_name.strip_prefix("refs/heads/").unwrap_or(&full_name).to_owned();
    }
    if known(&oid).is_some() {
        return Ok(fetched);
    }
    let cut = depth.is_some() || !shallow.is_empty();
    if cut && !discovered.has("shallow") {
        return Err(Error::RemoteCapability { capability: "shallow".to_owned(), parameter: "depth".to_owned() });
    }
    let capabilities = discovered.filter(&["multi_ack_detailed", "side-band-64k", "ofs-delta", AGENT]);
    let mut body = pkt::encode(format!("want {oid} {}\n", capabilities.join(" ")).as_bytes());
    for cut_at in shallow {
        body.extend_from_slice(&pkt::encode(format!("shallow {cut_at}\n").as_bytes()));
    }
    if let Some(depth) = depth {
        body.extend_from_slice(&pkt::encode(format!("deepen {depth}\n").as_bytes()));
    }
    body.extend_from_slice(pkt::FLUSH);
    // The commits the remote may know : what they reach is not sent again.
    for have in haves.iter().take(256) {
        body.extend_from_slice(&pkt::encode(format!("have {have}\n").as_bytes()));
    }
    body.extend_from_slice(&pkt::encode(b"done\n"));
    let response = post(http, remote, "git-upload-pack", body).await?;
    let answer = read_fetch_answer(&response.body)?;
    fetched.objects = pack::read(&answer.pack, known)?;
    fetched.shallow = answer.shallow;
    fetched.unshallow = answer.unshallow;
    if !fetched.objects.contains_key(&oid) && known(&oid).is_none() {
        return Err(Error::NotFound(oid.to_hex()));
    }
    Ok(fetched)
}

/// What `git-upload-pack` answered a fetch : the commits it cut the history at, the ones it no longer cuts, the pack.
struct FetchAnswer {
    shallow: Vec<Oid>,
    unshallow: Vec<Oid>,
    pack: Vec<u8>,
}

/// The answer of a fetch ([`read_upload_pack`], with the commits a deeper history no longer cuts).
fn read_fetch_answer(body: &[u8]) -> Result<FetchAnswer> {
    let parse = |text: &str| {
        Oid::parse(text.trim())
            .ok_or_else(|| Error::Corrupt(format!("Expected a 40-char hex object id but saw \"{text}\".")))
    };
    let mut reader = pkt::Reader::new(body);
    let mut answer = FetchAnswer { shallow: Vec::new(), unshallow: Vec::new(), pack: Vec::new() };
    loop {
        let rest = reader.rest();
        if rest.starts_with(b"PACK") {
            answer.pack = rest.to_vec();
            return Ok(answer);
        }
        let Some(next) = reader.next_pkt()? else { return Err(Error::EmptyResponse) };
        let Pkt::Data(data) = next else { continue };
        let line = pkt::text(data);
        if let Some(oid) = line.strip_prefix("shallow ") {
            answer.shallow.push(parse(oid)?);
        } else if let Some(oid) = line.strip_prefix("unshallow ") {
            answer.unshallow.push(parse(oid)?);
        } else if line.starts_with("ACK") && line.split(' ').count() > 2 {
            // `ACK <oid> common`, `ACK <oid> ready` : the remote knows the commit.
        } else if line.starts_with("NAK") || line.starts_with("ACK") {
            break;
        } else if let Some(message) = line.strip_prefix("ERR ") {
            return Err(Error::Remote(message.to_owned()));
        } else {
            // A first frame of the side band, or a pack without one.
            answer.pack = demux(body, body.len() - reader.rest().len() - data.len() - 4)?;
            return Ok(answer);
        }
    }
    let at = body.len() - reader.rest().len();
    answer.pack = if reader.rest().starts_with(b"PACK") { reader.rest().to_vec() } else { demux(body, at)? };
    Ok(answer)
}

/// Where a branch of a remote is : its commit (`None` when the remote has no such branch), and the branch `HEAD`
/// points to there.
///
/// # Errors
///
/// What [`discover`] throws.
pub async fn branch_head(http: &impl Http, remote: &Remote, branch: &str) -> Result<(Option<Oid>, Option<String>)> {
    let discovered = discover(http, remote, "git-upload-pack").await?;
    let head = discovered.refs.get(&format!("refs/heads/{branch}")).copied();
    Ok((head, default_branch_of(&discovered)))
}

/// Pushes a branch with the objects the caller chose (`git push` of `refs/heads/<branch>`) : the remote's branch goes
/// from `expected` (`None` : the branch is new there) to `new` (`None` deletes it). A remote whose branch is not at
/// `expected` any more refuses, as a push which is no fast-forward : somebody pushed since. `objects` are what the
/// remote does not have of `new` : every commit since `expected`, with their trees and blobs.
///
/// # Errors
///
/// The errors of [`discover`], `PushRejectedError` for a branch which moved on (or which is there already when it
/// was to be new), and the refusal of the remote.
pub async fn push_objects(
    http: &impl Http,
    remote: &Remote,
    branch: &str,
    expected: Option<Oid>,
    new: Option<Oid>,
    objects: &[(Oid, &Object)],
) -> Result<PushResult> {
    let discovered = discover(http, remote, "git-receive-pack").await?;
    let full_name = format!("refs/heads/{branch}");
    let old = discovered.refs.get(&full_name).copied().unwrap_or(Oid::ZERO);
    let new_oid = new.unwrap_or(Oid::ZERO);
    if old != expected.unwrap_or(Oid::ZERO) && old != new_oid {
        return Err(Error::NotFastForward);
    }
    let capabilities = discovered.filter(&["report-status", "side-band-64k", AGENT]);
    let mut body = pkt::encode(format!("{old} {new_oid} {full_name}\0 {}\n", capabilities.join(" ")).as_bytes());
    body.extend_from_slice(pkt::FLUSH);
    if new.is_some() {
        body.extend_from_slice(&pack::write(objects));
    }
    let response = post(http, remote, "git-receive-pack", body).await?;
    let headers = response.headers.clone();
    let report = if capabilities.iter().any(|capability| capability == "side-band-64k") {
        demux(&response.body, 0)?
    } else {
        response.body
    };
    let mut result = read_report(&report)?;
    result.headers = headers;
    Ok(result)
}

async fn post(http: &impl Http, remote: &Remote, service: &str, body: Vec<u8>) -> Result<Response> {
    let mut headers = remote.headers();
    headers.push(("content-type".to_owned(), format!("application/x-{service}-request")));
    headers.push(("accept".to_owned(), format!("application/x-{service}-result")));
    let request = Request { method: "POST", url: format!("{}/{service}", remote.url), headers, body };
    let response = send(http, request).await?;
    if response.status != 200 {
        return Err(Error::Http {
            status: response.status,
            status_text: response.status_text,
            body: String::from_utf8_lossy(&response.body).into_owned(),
        });
    }
    Ok(response)
}

/// The answer of `git-upload-pack` (`parseUploadPackResponse`) : the commits it cut the history at, and the pack.
fn read_upload_pack(body: &[u8]) -> Result<(Vec<Oid>, Vec<u8>)> {
    let mut reader = pkt::Reader::new(body);
    let mut shallows = Vec::new();
    // The lines before the pack : shallow, unshallow, ACK and NAK.
    loop {
        let rest = reader.rest();
        if rest.starts_with(b"PACK") {
            return Ok((shallows, rest.to_vec()));
        }
        let Some(next) = reader.next_pkt()? else { return Err(Error::EmptyResponse) };
        let Pkt::Data(data) = next else { continue };
        let line = pkt::text(data);
        if let Some(oid) = line.strip_prefix("shallow ") {
            shallows.push(
                Oid::parse(oid.trim())
                    .ok_or_else(|| Error::Corrupt(format!("Expected a 40-char hex object id but saw \"{oid}\".")))?,
            );
        } else if line.starts_with("unshallow ") || (line.starts_with("ACK") && line.split(' ').count() > 2) {
            // Nothing to keep.
        } else if line.starts_with("NAK") || line.starts_with("ACK") {
            break;
        } else if let Some(message) = line.strip_prefix("ERR ") {
            return Err(Error::Remote(message.to_owned()));
        } else {
            // A first frame of the side band, or a pack without one.
            return demux(body, body.len() - reader.rest().len() - data.len() - 4).map(|pack| (shallows, pack));
        }
    }
    let at = body.len() - reader.rest().len();
    if reader.rest().starts_with(b"PACK") {
        return Ok((shallows, reader.rest().to_vec()));
    }
    demux(body, at).map(|pack| (shallows, pack))
}

/// The bytes of band 1 of the side band from `at` on; band 3 is an error of the remote.
fn demux(body: &[u8], at: usize) -> Result<Vec<u8>> {
    let mut reader = pkt::Reader::new(&body[at..]);
    let mut pack = Vec::new();
    while let Some(next) = reader.next_pkt()? {
        let Pkt::Data(data) = next else { continue };
        match data.first() {
            Some(1) => pack.extend_from_slice(&data[1..]),
            Some(2) => {}
            Some(3) => return Err(Error::Remote(pkt::text(&data[1..]))),
            _ => return Err(Error::Corrupt("The answer of the remote has a frame of no band.".to_owned())),
        }
    }
    Ok(pack)
}

/// Pushes a branch (`git.push` of `refs/heads/<branch>`) : moves it from what the remote has to `new` (`None`
/// deletes it), with a pack of the objects of `new` which the remote's commit of the branch does not have.
///
/// # Errors
///
/// What isomorphic-git throws : the errors of [`discover`], `PushRejectedError` for a branch which moved on, and
/// the refusal of the remote.
pub async fn push(
    http: &impl Http,
    remote: &Remote,
    repo: &Repo,
    branch: &str,
    new: Option<Oid>,
    force: bool,
) -> Result<PushResult> {
    let discovered = discover(http, remote, "git-receive-pack").await?;
    let full_name = resolve(&discovered.refs, branch).map_or_else(|| format!("refs/heads/{branch}"), |(name, _)| name);
    let old = discovered.refs.get(&full_name).copied().unwrap_or(Oid::ZERO);
    let new_oid = new.unwrap_or(Oid::ZERO);
    let mut pack_bytes = Vec::new();
    if let Some(new) = new {
        if !force && !old.is_zero() && new != old && !is_descendant(repo, &new, &old) {
            return Err(Error::NotFastForward);
        }
        let known: Vec<Oid> = if old.is_zero() { Vec::new() } else { vec![old] };
        let objects = if new == old { Vec::new() } else { repo.objects_to_send(&new, &known)? };
        let objects: Vec<(Oid, &Object)> = objects;
        pack_bytes = pack::write(&objects);
    }
    let capabilities = discovered.filter(&["report-status", "side-band-64k", AGENT]);
    let mut body = pkt::encode(format!("{old} {new_oid} {full_name}\0 {}\n", capabilities.join(" ")).as_bytes());
    body.extend_from_slice(pkt::FLUSH);
    body.extend_from_slice(&pack_bytes);
    let response = post(http, remote, "git-receive-pack", body).await?;
    let headers = response.headers.clone();
    let report = if capabilities.iter().any(|capability| capability == "side-band-64k") {
        demux(&response.body, 0)?
    } else {
        response.body
    };
    let mut result = read_report(&report)?;
    result.headers = headers;
    Ok(result)
}

/// What a push gives (`PushResult` of isomorphic-git) : whether the remote unpacked the objects, and what became
/// of each ref.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PushResult {
    /// `unpack ok`.
    pub ok: bool,
    /// What the remote said instead of `unpack ok`.
    pub error: Option<String>,
    /// Each ref the remote reported on : its name, whether it moved, and the reason it did not.
    pub refs: Vec<(String, bool, String)>,
    /// The headers of the answer of the remote.
    pub headers: Vec<(String, String)>,
}

/// Whether `ancestor` is `oid` or one of its parents, as far as the repository has them.
fn is_descendant(repo: &Repo, oid: &Oid, ancestor: &Oid) -> bool {
    let mut next = vec![*oid];
    let mut seen = std::collections::HashSet::new();
    while let Some(oid) = next.pop() {
        if oid == *ancestor {
            return true;
        }
        if !seen.insert(oid) {
            continue;
        }
        if let Ok(commit) = repo.commit(&oid) {
            next.extend(commit.parents);
        }
    }
    false
}

/// The report of `git-receive-pack` (`parseReceivePackResponse`).
fn read_report(body: &[u8]) -> Result<PushResult> {
    let mut reader = pkt::Reader::new(body);
    let mut text = String::new();
    while let Some(next) = reader.next_pkt()? {
        if let Pkt::Data(data) = next {
            text.push_str(&String::from_utf8_lossy(data));
            text.push('\n');
        }
    }
    let mut lines = text.split('\n');
    let first = lines.next().unwrap_or_default();
    let Some(unpack) = first.strip_prefix("unpack ") else {
        return Err(Error::Parse {
            expected: "unpack ok\" or \"unpack [error message]".to_owned(),
            received: first.to_owned(),
        });
    };
    let mut result = PushResult { ok: first == "unpack ok", ..PushResult::default() };
    if !result.ok {
        result.error = Some(unpack.to_owned());
    }
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let status = line.get(..2).unwrap_or_default();
        let rest = line.get(3..).unwrap_or_default();
        let (name, error) = rest.split_once(' ').unwrap_or((rest, ""));
        match result.refs.iter_mut().find(|(known, _, _)| known == name) {
            Some(known) => *known = (name.to_owned(), status == "ok", error.to_owned()),
            None => result.refs.push((name.to_owned(), status == "ok", error.to_owned())),
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_are_taken_from_the_address_as_isomorphic_git_takes_them() {
        let remote = Remote::of("https://user:p%40ss@github.com/acme/repo.git");
        assert_eq!(remote.url, "https://github.com/acme/repo.git");
        assert_eq!(remote.authorization.as_deref(), Some("Basic dXNlcjpwJTQwc3M="));
        // The last `@` before the first `/` ends them; a second `:` cuts the password.
        let remote = Remote::of("https://a:b:c@x@host/r");
        assert_eq!(remote.url, "https://host/r");
        assert_eq!(remote.authorization.as_deref(), Some("Basic YTpi"));
        let remote = Remote::of("https://host/r@x");
        assert_eq!((remote.url.as_str(), remote.authorization), ("https://host/r@x", None));
    }

    #[test]
    fn an_advertisement_is_read() {
        let oid = "ce013625030ba8dba906f756967f9e9ca394464a";
        let mut body = pkt::encode(b"# service=git-upload-pack\n");
        body.extend_from_slice(pkt::FLUSH);
        body.extend_from_slice(&pkt::encode(
            format!("{oid} HEAD\0shallow side-band-64k symref=HEAD:refs/heads/main\n").as_bytes(),
        ));
        body.extend_from_slice(&pkt::encode(format!("{oid} refs/heads/main\n").as_bytes()));
        body.extend_from_slice(pkt::FLUSH);
        let discovered = parse_advertisement(&body, "git-upload-pack").expect("refs");
        assert_eq!(discovered.refs.len(), 2);
        assert!(discovered.has("shallow"));
        assert_eq!(discovered.filter(&["shallow", "ofs-delta", "side-band-64k"]), ["shallow", "side-band-64k"]);
        assert_eq!(resolve(&discovered.refs, "main").map(|(name, _)| name), Some("refs/heads/main".to_owned()));
        assert!(resolve(&discovered.refs, "dev").is_none());
    }
}
