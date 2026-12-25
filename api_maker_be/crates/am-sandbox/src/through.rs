//! How the server reaches what listens inside a sandbox : through the agent of the sandbox, which takes a connection only
//! with the token of the sandbox, and hands it on once the server said what it is for.

use std::path::PathBuf;
use std::time::Duration;

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

/// A connection, of whatever kind.
pub trait Stream: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send {}
impl<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send> Stream for T {}

/// How the server reaches what listens on the loopback of a sandbox (a program the server started there :
/// [`crate::house`]) : through the agent of the sandbox, which takes the connection only with the token of the sandbox
/// (`{"t":"port"}` of `am_agent`). Its socket first, else its own address, else the port of this machine.
#[derive(Clone)]
pub struct ThroughAgent {
    /// The Unix socket of the agent, when it has one.
    pub socket: Option<PathBuf>,
    /// The address of its own the sandbox answers on, when this machine reaches it there.
    pub address: Option<std::net::IpAddr>,
    /// The port of this machine the agent answers on.
    pub port: u16,
    /// The token of the sandbox.
    pub(crate) token: String,
}

impl std::fmt::Debug for ThroughAgent {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the token.
        formatter
            .debug_struct("ThroughAgent")
            .field("socket", &self.socket)
            .field("address", &self.address)
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

impl ThroughAgent {
    /// The token its agent asks of every connection.
    pub(crate) fn token(&self) -> &str {
        &self.token
    }

    /// A connection of the agent whose first frame is `frame`, once the agent answered `expected`.
    pub(crate) async fn asks(
        &self,
        frame: &[u8],
        expected: &[u8],
        patience: Duration,
    ) -> std::io::Result<Box<dyn Stream>> {
        let mut stream = self.reached().await?;
        stream.write_all(frame).await?;
        stream.flush().await?;
        let answer = tokio::time::timeout(patience, read_answer(&mut stream))
            .await
            .map_err(|_| std::io::Error::other("the agent of the sandbox did not answer in time"))??;
        if answer == expected {
            return Ok(stream);
        }
        let said = serde_json::from_slice::<serde_json::Value>(&answer)
            .ok()
            .and_then(|answer| answer.get("message").and_then(serde_json::Value::as_str).map(str::to_owned))
            .unwrap_or_else(|| String::from_utf8_lossy(&answer).into_owned());
        Err(std::io::Error::new(
            std::io::ErrorKind::ConnectionRefused,
            format!("the agent of the sandbox refused : {said}"),
        ))
    }

    /// A connection to the agent.
    pub(crate) async fn reached(&self) -> std::io::Result<Box<dyn Stream>> {
        #[cfg(unix)]
        if let Some(socket) = &self.socket
            && let Ok(stream) = tokio::net::UnixStream::connect(socket).await
        {
            return Ok(Box::new(stream));
        }
        if let Some(address) = self.address
            && let Ok(Ok(stream)) = tokio::time::timeout(
                Duration::from_secs(2),
                tokio::net::TcpStream::connect((address, crate::agent::PORT)),
            )
            .await
        {
            let _ = stream.set_nodelay(true);
            return Ok(Box::new(stream));
        }
        let stream = tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, self.port)).await?;
        let _ = stream.set_nodelay(true);
        Ok(Box::new(stream))
    }
}

/// Reads a frame of the agent of a sandbox : what it says of a connection.
pub(crate) async fn read_answer(stream: &mut (impl tokio::io::AsyncRead + Unpin)) -> std::io::Result<Vec<u8>> {
    let mut length = [0_u8; 4];
    stream.read_exact(&mut length).await?;
    let length = u32::from_be_bytes(length) as usize;
    if length > am_agent::MAX_FIRST_FRAME {
        return Err(std::io::Error::other("the agent answered too long a frame"));
    }
    let mut frame = vec![0_u8; length];
    stream.read_exact(&mut frame).await?;
    Ok(frame)
}
