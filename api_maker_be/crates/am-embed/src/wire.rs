//! The pipe of a runner to its backend, read and written by the agent itself.
//!
//! A runner talks to its backend over two descriptors : in a sandbox both are the socket of the connection the
//! backend opened, on the machine of the backend two pipes. The runtime of a language reads them on the thread
//! which runs the code of the account, or on one more thread of its own : every frame would wait for that code, or
//! cross to it. So an agent takes the pipe over : it reads and writes it on its own threads, and only what the code
//! itself is to see goes to the language.
//!
//! The descriptors are copies of the ones it is given : what the runtime does with its own never closes them.
#![allow(
    unsafe_code,
    reason = "the pipe of the process is taken over by its descriptors, which the runner names by their numbers"
)]

use std::os::fd::{BorrowedFd, OwnedFd, RawFd};
use std::os::unix::fs::FileTypeExt as _;

use am_sandbox::{Reader, Writer};

/// What a descriptor of the pipe of a runner is.
enum End {
    /// A socket : the connection the backend opened to a sandbox.
    Socket,
    /// A pipe : what a process on the machine of the backend is started with.
    Pipe,
}

fn end_of(descriptor: &OwnedFd) -> std::io::Result<End> {
    let kind = std::fs::File::from(descriptor.try_clone()?).metadata()?.file_type();
    if kind.is_socket() {
        Ok(End::Socket)
    } else if kind.is_fifo() {
        Ok(End::Pipe)
    } else {
        Err(std::io::Error::other("the pipe of the runner is neither a socket nor a pipe"))
    }
}

/// A socket of the process, as the threads of the agent read or write it.
fn socket(descriptor: OwnedFd) -> std::io::Result<tokio::net::TcpStream> {
    let socket = std::net::TcpStream::from(descriptor);
    socket.set_nonblocking(true)?;
    // A frame leaves when it is written. A socket of the machine itself has no such setting : it needs none.
    let _ = socket.set_nodelay(true);
    tokio::net::TcpStream::from_std(socket)
}

/// The pipe of a runner, as the agent reads and writes it : `input` and `output` are the descriptors the runner
/// would read its frames from and write them to (`0` and `1` unless the runner moved them). Called inside the
/// runtime the pipe is read on.
///
/// In a sandbox both are the one socket of its backend : it is read through the copy of the one and written through
/// the copy of the other, as two sockets are.
///
/// # Errors
///
/// When they are neither sockets nor pipes, or the system refuses to hand a copy of them over.
pub(crate) fn take_over(input: RawFd, output: RawFd) -> std::io::Result<(Reader, Writer)> {
    if input < 0 || output < 0 {
        return Err(std::io::Error::other("the pipe of the runner is named by no descriptor"));
    }
    // SAFETY: the runner names a descriptor of its own process (it is not negative), open for as long as it runs :
    // it is borrowed for the two lines below only, where a copy of it is made.
    let input = unsafe { BorrowedFd::borrow_raw(input) };
    // SAFETY: the same, for the descriptor the frames are written to.
    let output = unsafe { BorrowedFd::borrow_raw(output) };
    let (input, output) = (input.try_clone_to_owned()?, output.try_clone_to_owned()?);
    // Both are looked at before either is taken : a runner whose pipe can not be taken keeps it as it was.
    let (reads, writes) = (end_of(&input)?, end_of(&output)?);
    let reader: Reader = match reads {
        End::Socket => Box::new(socket(input)?),
        End::Pipe => Box::new(tokio::net::unix::pipe::Receiver::from_owned_fd(input)?),
    };
    let writer: Writer = match writes {
        End::Socket => Box::new(socket(output)?),
        End::Pipe => Box::new(tokio::net::unix::pipe::Sender::from_owned_fd(output)?),
    };
    Ok((reader, writer))
}
