//! What the server and the program `am_tools` say to each other, on the input and the output of the program.
//!
//! Each message is a **frame** : the length of its head (4 bytes, little endian), its head (JSON), the length of its
//! body (4 bytes), its body (bytes as they are : the image a compression is asked for, the image it made ; empty for
//! the other messages). Nothing else is ever written on the output of the program : what it logs goes to its error
//! output.
//!
//! - The program starts with [`FromProgram::Hello`] : the [`PROTOCOL`] it speaks. A server talks only to a program of
//!   its own protocol.
//! - The server asks ([`ToProgram::Ask`], a number of its own for each) ; the program answers each ask once
//!   ([`FromProgram::Answer`], with that number), in the order they end, many at once.
//! - The program ends when its input ends : the server closes it when nothing was asked for a while.

use std::io::{Read, Write};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The protocol of these messages : a server and a program of another number do not talk. It changes with any message
/// or any meaning of one.
pub const PROTOCOL: u32 = 3;

/// The longest head and the longest body of a frame : nothing asked or answered is near it (a file of a website is
/// at most a few MiB), a length beyond it is a frame which went wrong.
pub const LONGEST: usize = 1 << 30;

/// TypeScript compiled to JavaScript : the JavaScript, a CommonJS module, and its source map (version 3, JSON).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Compiled {
    /// The JavaScript.
    pub code: String,
    /// The source map from `code` to the TypeScript, empty when there is none.
    pub map: String,
}

/// A file of an SSR website compiled : its JavaScript, its source map and what it says of itself.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Page {
    /// The JavaScript, its JSX compiled to string templates.
    pub code: String,
    /// The source map, the file named by its path.
    pub map: String,
    /// What the file says of itself.
    pub facts: am_code::ssr::Facts,
}

/// A library of JavaScript the program runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Library {
    /// quicktype-core : the models of a JSON value.
    Quicktype,
    /// postman-code-generators, with postman-collection and qs : a request as code.
    Postman,
}

impl Library {
    /// Its name, as the program logs it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Quicktype => "quicktype",
            Self::Postman => "postman",
        }
    }
}

/// What the program is asked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Ask {
    /// TypeScript to JavaScript (`am_tsc::to_javascript`).
    Compile {
        /// The TypeScript.
        code: String,
    },
    /// TypeScript to JavaScript as a save of the code of an account compiles it : [`Ask::Compile`], with whether
    /// the JavaScript is lean sealed into it (`am_parse::lean`, `am_code::lean::seal`), which a request reads in the
    /// code.
    CompileToRun {
        /// The TypeScript.
        code: String,
    },
    /// TypeScript to JavaScript which says where it is (`am_tsc::to_marked_javascript`) : where an error of settings
    /// is.
    CompileMarked {
        /// The TypeScript.
        code: String,
    },
    /// A file of an SSR website (`am_tsc::ssr::compile`).
    CompilePage {
        /// Its place in the website (`pages/index.tsx`) : TSX or TypeScript by its extension.
        path: String,
        /// Its text.
        code: String,
    },
    /// The declarations of TypeScript of a piece of code (`.d.ts`, `am_tsc::to_declarations`).
    Declarations {
        /// The TypeScript.
        code: String,
    },
    /// What `@swc/core` answers for code which is no text (`am_tsc::error_of_non_text`).
    NonText {
        /// The JSON of the value which was sent as code.
        json: String,
    },
    /// A call of a function of a library of JavaScript : its arguments and its value as JSON.
    Library {
        /// The library.
        library: Library,
        /// The function (`model`, `snippet`, `languageList`, the functions of the audit).
        function: String,
        /// The arguments, a list.
        arguments: Value,
    },
    /// An image made smaller (`am_images::compress`) : the image is the body of the frame.
    Compress {
        /// How.
        options: am_images::Options,
    },
    /// Whether compiled code is lean (`am_parse::lean`) : code compiled before its saves sealed it, the first time
    /// a request runs it.
    Lean {
        /// The JavaScript.
        code: String,
    },
    /// Whether a name is one JavaScript takes for a variable (`am_parse::is_variable_name`).
    IsVariableName {
        /// The name.
        name: String,
    },
    /// What a pre-hook written in TypeScript does with the request (`am_parse::hooks::analyze`).
    AnalyzeHook {
        /// The TypeScript.
        code: String,
    },
    /// The code of a schema changed to follow its table (`am_parse::schema::patched`).
    PatchSchema {
        /// The code of the schema.
        code: String,
        /// What the table says of its columns.
        columns: Vec<am_code::schema::Column>,
        /// What differs between the table and the schema.
        differences: Vec<am_code::schema::Settle>,
        /// The columns the table renamed, from and to.
        renames: Vec<(String, String)>,
    },
}

impl Ask {
    /// What the ask is, in a word : for the log, and for what the server says when the program did not answer.
    #[must_use]
    pub const fn what(&self) -> &'static str {
        match self {
            Self::Compile { .. } => "compile",
            Self::CompileToRun { .. } => "compileToRun",
            Self::CompileMarked { .. } => "compileMarked",
            Self::CompilePage { .. } => "compilePage",
            Self::Declarations { .. } => "declarations",
            Self::NonText { .. } => "nonText",
            Self::Library { .. } => "library",
            Self::Compress { .. } => "compress",
            Self::Lean { .. } => "lean",
            Self::IsVariableName { .. } => "isVariableName",
            Self::AnalyzeHook { .. } => "analyzeHook",
            Self::PatchSchema { .. } => "patchSchema",
        }
    }
}

/// What the program answers an ask.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[allow(clippy::large_enum_variant, reason = "a message is written or read once, never kept")]
pub enum Answer {
    /// For [`Ask::Compile`], [`Ask::CompileToRun`] and [`Ask::CompileMarked`] : the JavaScript, or what the compiler
    /// refused the code with.
    Compiled {
        /// What was made.
        made: Result<Compiled, String>,
    },
    /// For [`Ask::CompilePage`].
    Page {
        /// What was made.
        made: Result<Page, String>,
    },
    /// For [`Ask::Declarations`] and [`Ask::NonText`] : a text, or why there is none.
    Text {
        /// What was made.
        made: Result<String, String>,
    },
    /// For [`Ask::Library`] : the value of the function, or what it threw.
    Value {
        /// What was made.
        made: Result<Value, String>,
    },
    /// For [`Ask::Compress`] : the image made (its bytes are the body of the frame), or why there is none.
    Compressed {
        /// What was made.
        made: Result<am_images::Compressed, am_images::Error>,
    },
    /// For [`Ask::Lean`].
    Lean {
        /// Whether the code is lean.
        verdict: am_code::lean::Verdict,
    },
    /// For [`Ask::IsVariableName`].
    Yes {
        /// Whether it is.
        yes: bool,
    },
    /// For [`Ask::AnalyzeHook`].
    Hook {
        /// What the hook does.
        analysis: am_code::hooks::Analysis,
    },
    /// For [`Ask::PatchSchema`] : the code changed, or why it was not.
    Schema {
        /// What was made.
        made: Result<am_code::schema::Patched, String>,
    },
    /// The program could not read the ask : another protocol, a frame which went wrong.
    Refused {
        /// Why.
        why: String,
    },
}

/// What the server writes to the program.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ToProgram {
    /// An ask, under a number of the server's.
    Ask {
        /// The number : the answer carries it.
        id: u64,
        /// What is asked.
        ask: Ask,
    },
}

/// What the program writes to the server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::large_enum_variant, reason = "a message is written or read once, never kept")]
pub enum FromProgram {
    /// Its first message.
    Hello {
        /// The protocol it speaks ([`PROTOCOL`]).
        protocol: u32,
        /// Its version (`4.0.0-beta.8`).
        version: String,
        /// Its process.
        pid: u32,
    },
    /// The answer of an ask.
    Answer {
        /// The number of the ask.
        id: u64,
        /// The answer.
        answer: Answer,
    },
}

/// A frame : a message with the bytes of its body.
///
/// # Errors
///
/// A head or a body longer than [`LONGEST`], a message which is no JSON (which a message of these types never is).
pub fn frame(head: &impl Serialize, body: &[u8]) -> std::io::Result<Vec<u8>> {
    let head = serde_json::to_vec(head).map_err(std::io::Error::other)?;
    if head.len() > LONGEST || body.len() > LONGEST {
        return Err(std::io::Error::other("a message too long to be written"));
    }
    let mut out = Vec::with_capacity(8 + head.len() + body.len());
    out.extend_from_slice(&length_of(head.len()).to_le_bytes());
    out.extend_from_slice(&head);
    out.extend_from_slice(&length_of(body.len()).to_le_bytes());
    out.extend_from_slice(body);
    Ok(out)
}

/// A length which fits : every length written is at most [`LONGEST`].
fn length_of(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}

/// Writes a message.
///
/// # Errors
///
/// What writing failed with.
pub fn write_frame(out: &mut impl Write, head: &impl Serialize, body: &[u8]) -> std::io::Result<()> {
    out.write_all(&frame(head, body)?)?;
    out.flush()
}

/// Reads the next frame : its head and its body. `None` once the input ended between frames.
///
/// # Errors
///
/// An input which ends inside a frame, a length beyond [`LONGEST`], what reading failed with.
pub fn read_frame(input: &mut impl Read) -> std::io::Result<Option<(Vec<u8>, Vec<u8>)>> {
    let mut length = [0_u8; 4];
    // The end of the input between two frames is the end of the talk ; inside one, a frame which went wrong.
    let mut got = 0;
    while got < 4 {
        match input.read(&mut length[got..])? {
            0 if got == 0 => return Ok(None),
            0 => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            read => got += read,
        }
    }
    let head = read_part(input, length)?;
    input.read_exact(&mut length)?;
    let body = read_part(input, length)?;
    Ok(Some((head, body)))
}

/// The room taken at once for a part of a frame. The room for a longer one is taken as its bytes come : four bytes
/// which only say a length (a frame cut short, bytes on the pipe which are no frame) cost nothing, where the room of
/// what they said, up to [`LONGEST`], was taken before a byte of it came, on a computer which may not have it.
const ROOM_AT_ONCE: usize = 1 << 20;

/// The length of a part of a frame, as its four bytes say it.
fn length_said(length: [u8; 4]) -> std::io::Result<usize> {
    let length = usize::try_from(u32::from_le_bytes(length)).unwrap_or(usize::MAX);
    if length > LONGEST {
        return Err(std::io::Error::other(format!("a frame of {length} bytes")));
    }
    Ok(length)
}

/// A part read whole, or the input ended inside it.
fn whole(part: Vec<u8>, length: usize) -> std::io::Result<Vec<u8>> {
    if part.len() < length { Err(std::io::ErrorKind::UnexpectedEof.into()) } else { Ok(part) }
}

/// A part of a frame whose length was read.
fn read_part(input: &mut impl Read, length: [u8; 4]) -> std::io::Result<Vec<u8>> {
    let length = length_said(length)?;
    let mut part = Vec::with_capacity(length.min(ROOM_AT_ONCE));
    Read::by_ref(input).take(u64::try_from(length).unwrap_or(u64::MAX)).read_to_end(&mut part)?;
    whole(part, length)
}

/// Reads the next frame of an input of the runtime : as [`read_frame`].
///
/// # Errors
///
/// As [`read_frame`].
pub async fn read_frame_async(
    input: &mut (impl tokio::io::AsyncRead + Unpin),
) -> std::io::Result<Option<(Vec<u8>, Vec<u8>)>> {
    use tokio::io::AsyncReadExt as _;
    let mut length = [0_u8; 4];
    let mut got = 0;
    while got < 4 {
        match input.read(&mut length[got..]).await? {
            0 if got == 0 => return Ok(None),
            0 => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            read => got += read,
        }
    }
    let head = read_part_async(input, length).await?;
    input.read_exact(&mut length).await?;
    let body = read_part_async(input, length).await?;
    Ok(Some((head, body)))
}

async fn read_part_async(input: &mut (impl tokio::io::AsyncRead + Unpin), length: [u8; 4]) -> std::io::Result<Vec<u8>> {
    use tokio::io::AsyncReadExt as _;
    let length = length_said(length)?;
    let mut part = Vec::with_capacity(length.min(ROOM_AT_ONCE));
    input.take(u64::try_from(length).unwrap_or(u64::MAX)).read_to_end(&mut part).await?;
    whole(part, length)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_is_read_back_as_it_was_written() {
        let ask = ToProgram::Ask { id: 7, ask: Ask::Compile { code: "let a: number = 1;\n".to_owned() } };
        let mut written = Vec::new();
        write_frame(&mut written, &ask, b"").expect("written");
        let compress = ToProgram::Ask { id: 8, ask: Ask::Compress { options: am_images::Options::default() } };
        write_frame(&mut written, &compress, &[0xFF, 0xD8, 0xFF, 0, 1, 2]).expect("written");
        let mut input = written.as_slice();
        let (head, body) = read_frame(&mut input).expect("read").expect("a frame");
        assert_eq!(serde_json::from_slice::<ToProgram>(&head).expect("a message"), ask);
        assert!(body.is_empty());
        let (head, body) = read_frame(&mut input).expect("read").expect("a frame");
        assert_eq!(serde_json::from_slice::<ToProgram>(&head).expect("a message"), compress);
        assert_eq!(body, [0xFF, 0xD8, 0xFF, 0, 1, 2]);
        // The end of the input between frames is the end of the talk.
        assert!(read_frame(&mut input).expect("read").is_none());
    }

    #[test]
    fn an_input_which_ends_inside_a_frame_or_says_too_much_is_an_error() {
        let mut written = Vec::new();
        write_frame(&mut written, &FromProgram::Hello { protocol: PROTOCOL, version: "4".to_owned(), pid: 1 }, b"x")
            .expect("written");
        for cut in [1, 3, 5, written.len() - 1] {
            assert!(read_frame(&mut &written[..cut]).is_err(), "cut at {cut}");
        }
        let mut too_long = (u32::try_from(LONGEST).expect("fits") + 1).to_le_bytes().to_vec();
        too_long.extend_from_slice(b"{}");
        assert!(read_frame(&mut too_long.as_slice()).is_err());
    }

    /// An input which keeps the length of the largest room it was handed to read into.
    struct Watched<'a> {
        bytes: &'a [u8],
        largest: usize,
    }

    impl Read for Watched<'_> {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            self.largest = self.largest.max(into.len());
            self.bytes.read(into)
        }
    }

    impl tokio::io::AsyncRead for Watched<'_> {
        fn poll_read(
            mut self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
            into: &mut tokio::io::ReadBuf<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            let room = into.initialize_unfilled();
            let read = Read::read(&mut *self, room);
            if let Ok(read) = read {
                into.advance(read);
            }
            std::task::Poll::Ready(read.map(|_| ()))
        }
    }

    /// The bytes of a frame whose head says it is `said` bytes long, and which holds `held` of them.
    fn cut_short(said: usize, held: &[u8]) -> Vec<u8> {
        let mut bytes = u32::try_from(said).expect("a length which fits").to_le_bytes().to_vec();
        bytes.extend_from_slice(held);
        bytes
    }

    #[tokio::test]
    async fn a_frame_which_only_says_it_is_long_takes_no_room_and_a_long_one_is_read_whole() {
        // Four bytes which say a gigabyte, and three bytes after them (the program of the tools ended in a frame, or
        // wrote what is no frame) : the room of a gigabyte was taken before a byte of the frame came.
        let said = cut_short(LONGEST, &[1, 2, 3]);
        let mut input = Watched { bytes: &said, largest: 0 };
        let failed = read_frame(&mut input).expect_err("a frame cut short");
        assert_eq!(failed.kind(), std::io::ErrorKind::UnexpectedEof);
        assert!(input.largest <= 2 * ROOM_AT_ONCE, "a room of {} bytes", input.largest);
        let mut input = Watched { bytes: &said, largest: 0 };
        let failed = read_frame_async(&mut input).await.expect_err("a frame cut short");
        assert_eq!(failed.kind(), std::io::ErrorKind::UnexpectedEof);
        assert!(input.largest <= 2 * ROOM_AT_ONCE, "a room of {} bytes", input.largest);
        // Frames longer than the room taken at once, as long as it, and short ones : each is read whole, both ways.
        let bodies: Vec<Vec<u8>> = [3 * ROOM_AT_ONCE + 5, ROOM_AT_ONCE, ROOM_AT_ONCE + 1, 0, 2]
            .into_iter()
            .map(|length| (0..length).map(|at| u8::try_from(at % 251).unwrap_or(0)).collect())
            .collect();
        let hello = FromProgram::Hello { protocol: PROTOCOL, version: "4".to_owned(), pid: 1 };
        let mut written = Vec::new();
        for body in &bodies {
            write_frame(&mut written, &hello, body).expect("written");
        }
        let (mut input, mut later) = (written.as_slice(), written.as_slice());
        for body in &bodies {
            let (_, read) = read_frame(&mut input).expect("read").expect("a frame");
            assert!(read == *body, "a body of {} bytes", body.len());
            let (_, read) = read_frame_async(&mut later).await.expect("read").expect("a frame");
            assert!(read == *body, "a body of {} bytes, read by the runtime", body.len());
        }
        assert!(read_frame(&mut input).expect("read").is_none());
        assert!(read_frame_async(&mut later).await.expect("read").is_none());
    }

    #[test]
    fn the_messages_are_json_a_person_can_read() {
        let ask = ToProgram::Ask {
            id: 3,
            ask: Ask::Library {
                library: Library::Postman,
                function: "languageList".to_owned(),
                arguments: Value::Array(Vec::new()),
            },
        };
        assert_eq!(
            serde_json::to_string(&ask).expect("JSON"),
            r#"{"ask":{"id":3,"ask":{"kind":"library","library":"postman","function":"languageList","arguments":[]}}}"#
        );
        let answer = FromProgram::Answer {
            id: 3,
            answer: Answer::Compiled { made: Ok(Compiled { code: "1".to_owned(), map: String::new() }) },
        };
        assert_eq!(
            serde_json::to_string(&answer).expect("JSON"),
            r#"{"answer":{"id":3,"answer":{"kind":"compiled","made":{"Ok":{"code":"1","map":""}}}}}"#
        );
    }

    #[test]
    fn the_errors_of_images_cross_with_their_kind() {
        let answer = Answer::Compressed { made: Err(am_images::Error::NotWritten(am_images::Format::Gif)) };
        let json = serde_json::to_string(&answer).expect("JSON");
        assert_eq!(serde_json::from_str::<Answer>(&json).expect("read"), answer);
    }
}
