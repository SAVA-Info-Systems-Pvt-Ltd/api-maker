//! Rows of a database, handed over as they arrive.
//!
//! An API which streams its answer reads the rows a bunch at a time. Each kind of database has a reader which
//! owns the connection and the statement, and hands its bunches over through a [`Feed`]. The reader only starts
//! on the next bunch once the one before was taken : while a bunch is made into an answer, the next one is read
//! and nothing more, so a request holds two bunches at most, however slowly its caller reads. Rows which go to code
//! written as JSON ([`written`]) hold one bunch more : the one being written, between the two.

use am_value::json::raw::Form;
use bson::Bson;
use tokio::sync::mpsc;

use crate::error::{Outcome, Thrown};

/// The rows of one bunch (`StreamUtils.bunchSize`). Small bunches cost a query per bunch for the references of
/// the rows, large ones cost memory : a request holds two of them.
pub const BUNCH: usize = 1000;

/// What a bunch holds : its rows as values, or written as JSON already ([`Written`]).
pub trait Counted: Default {
    /// How many rows it holds.
    fn count(&self) -> usize;
}

impl Counted for Vec<Bson> {
    fn count(&self) -> usize {
        self.len()
    }
}

/// Rows written as JSON already, one after the other : what goes out of them needs no value of theirs.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Written {
    /// The text of the rows, each right after the one before.
    pub json: Vec<u8>,
    /// Where each row ends in [`Written::json`].
    pub ends: Vec<usize>,
}

impl Written {
    /// An empty bunch, with room for one of [`BUNCH`] rows.
    #[must_use]
    pub fn new() -> Self {
        Self { json: Vec::with_capacity(64 * 1024), ends: Vec::with_capacity(BUNCH) }
    }

    /// Notes that a row was written : it ends where the text ends now. `true` once the bunch is complete.
    pub fn ended_row(&mut self) -> bool {
        self.ends.push(self.json.len());
        self.ends.len() >= BUNCH
    }

    /// The text of each row, in their order.
    pub fn rows(&self) -> impl Iterator<Item = &[u8]> {
        let starts = std::iter::once(0).chain(self.ends.iter().copied());
        starts.zip(self.ends.iter().copied()).map(|(start, end)| &self.json[start..end])
    }
}

/// The rows of a statement as its driver reads them.
#[derive(Debug)]
pub enum Arriving {
    /// As values.
    Values(Bunches),
    /// Written as JSON of a form, straight from what the database sends.
    Written(Bunches<Written>, Form),
}

impl Counted for Written {
    fn count(&self) -> usize {
        self.ends.len()
    }
}

/// The rows of a statement, a bunch at a time.
#[derive(Debug)]
pub struct Bunches<T = Vec<Bson>> {
    receiver: mpsc::Receiver<Outcome<T>>,
    ended: bool,
    /// What is done with each bunch before it is handed on ([`Bunches::each`]).
    each: Option<Each<T>>,
}

/// Work on the rows of a bunch.
pub struct Each<T>(Box<dyn Fn(&mut T) + Send + Sync>);

impl<T> std::fmt::Debug for Each<T> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Each")
    }
}

/// Where a reader hands its bunches over.
#[derive(Debug)]
pub struct Feed<T = Vec<Bson>> {
    sender: mpsc::Sender<Outcome<T>>,
}

/// The place for one bunch, held once the bunch before was taken.
#[derive(Debug)]
pub struct Turn<'a, T = Vec<Bson>> {
    permit: mpsc::Permit<'a, Outcome<T>>,
}

/// A feed and the bunches which come out of it.
#[must_use]
pub fn channel<T>() -> (Feed<T>, Bunches<T>) {
    let (sender, receiver) = mpsc::channel(1);
    (Feed { sender }, Bunches { receiver, ended: false, each: None })
}

impl<T: Counted> Bunches<T> {
    /// The same bunches, each worked on before it is handed on. The work keeps the number of rows.
    #[must_use]
    pub fn each(mut self, work: Box<dyn Fn(&mut T) + Send + Sync>) -> Self {
        self.each = Some(Each(work));
        self
    }

    /// The next bunch : [`BUNCH`] rows, fewer at the end, none after it.
    ///
    /// # Errors
    ///
    /// What the database answered, or what went wrong on the way to it. The rows of a bunch which was not
    /// complete by then are not handed over.
    pub async fn next(&mut self) -> Outcome<T> {
        if self.ended {
            return Ok(T::default());
        }
        match self.receiver.recv().await {
            Some(Ok(mut bunch)) => {
                self.ended = bunch.count() < BUNCH;
                if let Some(Each(work)) = &self.each {
                    work(&mut bunch);
                }
                Ok(bunch)
            }
            Some(Err(thrown)) => {
                self.ended = true;
                Err(thrown)
            }
            // The reader is gone without a last bunch : it was stopped.
            None => {
                self.ended = true;
                Err(Thrown::exception("The database stream was closed before its end."))
            }
        }
    }
}

impl Bunches {
    /// Bunches which were read already : for tests, and for rows which need no database.
    #[must_use]
    pub fn of(bunches: Vec<Outcome<Vec<Bson>>>) -> Self {
        let (sender, receiver) = mpsc::channel(bunches.len().max(1));
        for bunch in bunches {
            // The channel has room for every one of them.
            let _ = sender.try_send(bunch);
        }
        Self { receiver, ended: false, each: None }
    }
}

/// Bunches of values written as JSON in a form, by a task of their own : each bunch is written while the one before it
/// is looked at, so what takes them does not wait for their text. A row is the text the writer of values of that form
/// gives it : JSON as a caller reads it, or the form of the runner of code (`am_sandbox::value`).
///
/// When nobody takes the written bunches any more, the task ends, and the reader of the values stops with it.
#[must_use]
pub fn written(mut bunches: Bunches, form: Form) -> Bunches<Written> {
    let (feed, written) = channel();
    tokio::spawn(async move {
        loop {
            let Some(turn) = feed.turn().await else { return };
            match bunches.next().await {
                Ok(rows) => {
                    let last = rows.len() < BUNCH;
                    let mut bunch = Written::new();
                    for row in &rows {
                        match form {
                            Form::Json => am_value::json::write_bson(&mut bunch.json, row),
                            Form::Tagged => am_sandbox::value::write(&mut bunch.json, row),
                        }
                        bunch.ended_row();
                    }
                    turn.give(bunch);
                    if last {
                        return;
                    }
                }
                Err(thrown) => return turn.fail(thrown),
            }
        }
    });
    written
}

impl<T> Feed<T> {
    /// Waits until the bunch before was taken. `None` when nobody reads the rows any more : the reader stops.
    pub async fn turn(&self) -> Option<Turn<'_, T>> {
        self.sender.reserve().await.ok().map(|permit| Turn { permit })
    }

    /// [`Feed::turn`] for a reader on a thread which may wait.
    pub fn turn_blocking(&self, runtime: &tokio::runtime::Handle) -> Option<Turn<'_, T>> {
        runtime.block_on(self.turn())
    }

    /// Whether nobody reads the rows any more.
    #[must_use]
    pub fn is_abandoned(&self) -> bool {
        self.sender.is_closed()
    }
}

impl<T> Turn<'_, T> {
    /// Hands a bunch over. A bunch of fewer than [`BUNCH`] rows is the last one.
    pub fn give(self, bunch: T) {
        self.permit.send(Ok(bunch));
    }

    /// Ends the rows with an error.
    pub fn fail(self, thrown: Thrown) {
        self.permit.send(Err(thrown));
    }
}

/// Rows collected into bunches by a reader : `add` says when a bunch is complete.
#[derive(Debug, Default)]
pub struct Bunch {
    rows: Vec<Bson>,
}

impl Bunch {
    /// An empty bunch. (Most requests ask for a page of a few rows : room for more is made when there are more.)
    #[must_use]
    pub fn new() -> Self {
        Self { rows: Vec::with_capacity(16) }
    }

    /// Adds a row. `true` once the bunch is complete.
    pub fn add(&mut self, row: Bson) -> bool {
        self.rows.push(row);
        self.rows.len() >= BUNCH
    }

    /// The rows collected so far, leaving the bunch empty.
    pub fn take(&mut self) -> Vec<Bson> {
        std::mem::replace(&mut self.rows, Vec::with_capacity(BUNCH))
    }

    /// The rows collected so far.
    #[must_use]
    pub fn into_rows(self) -> Vec<Bson> {
        self.rows
    }
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    fn rows(count: usize) -> Vec<Bson> {
        (0..count).map(|index| bson!({ "n": i64::try_from(index).unwrap_or(0) })).collect()
    }

    #[tokio::test]
    async fn the_next_bunch_is_read_only_once_the_one_before_was_taken() {
        let (feed, mut bunches) = channel();
        let reader = tokio::spawn(async move {
            let mut given = 0;
            for size in [BUNCH, BUNCH, 3] {
                let Some(turn) = feed.turn().await else { return given };
                turn.give(rows(size));
                given += 1;
            }
            given
        });
        // The reader has the place for its first bunch at once, and waits for the second.
        tokio::task::yield_now().await;
        assert!(!reader.is_finished());

        assert_eq!(bunches.next().await.map(|bunch| bunch.len()), Ok(BUNCH));
        assert_eq!(bunches.next().await.map(|bunch| bunch.len()), Ok(BUNCH));
        assert_eq!(bunches.next().await.map(|bunch| bunch.len()), Ok(3));
        // A bunch which is not full was the last one : nothing is waited for any more.
        assert_eq!(bunches.next().await, Ok(Vec::new()));
        assert_eq!(reader.await.ok(), Some(3));
    }

    #[tokio::test]
    async fn an_error_ends_the_rows() {
        let (feed, mut bunches) = channel();
        tokio::spawn(async move {
            if let Some(turn) = feed.turn().await {
                turn.give(rows(BUNCH));
            }
            if let Some(turn) = feed.turn().await {
                turn.fail(Thrown::exception("lost"));
            }
        });
        assert_eq!(bunches.next().await.map(|bunch| bunch.len()), Ok(BUNCH));
        assert_eq!(bunches.next().await, Err(Thrown::exception("lost")));
        assert_eq!(bunches.next().await, Ok(Vec::new()));
    }

    /// Rows written as JSON, `{"n":0}` and on.
    fn written(count: usize) -> Written {
        let mut written = Written::new();
        for index in 0..count {
            written.json.extend_from_slice(format!(r#"{{"n":{index}}}"#).as_bytes());
            written.ended_row();
        }
        written
    }

    #[test]
    fn rows_written_as_json_are_told_apart_by_where_they_end() {
        let mut bunch = Written::new();
        assert_eq!(bunch.count(), 0);
        assert_eq!(bunch.rows().count(), 0);
        bunch.json.extend_from_slice(br#"{"a":1}"#);
        assert!(!bunch.ended_row());
        bunch.json.extend_from_slice(br#"{"b":"x,y"}"#);
        assert!(!bunch.ended_row());
        let rows: Vec<&[u8]> = bunch.rows().collect();
        assert_eq!(rows, [br#"{"a":1}"#.as_slice(), br#"{"b":"x,y"}"#.as_slice()]);
        assert_eq!(bunch.count(), 2);
        // A bunch is complete with its thousandth row.
        let mut full = written(BUNCH - 1);
        full.json.extend_from_slice(b"{}");
        assert!(full.ended_row());
        assert_eq!(full.rows().last(), Some(b"{}".as_slice()));
    }

    #[tokio::test]
    async fn rows_written_as_json_arrive_like_rows_of_values() {
        let (feed, mut bunches) = channel::<Written>();
        tokio::spawn(async move {
            for size in [BUNCH, 2] {
                let Some(turn) = feed.turn().await else { return };
                turn.give(written(size));
            }
        });
        assert_eq!(bunches.next().await.map(|bunch| bunch.count()), Ok(BUNCH));
        let last = bunches.next().await.expect("the last bunch");
        assert_eq!(last.rows().collect::<Vec<_>>(), [br#"{"n":0}"#.as_slice(), br#"{"n":1}"#.as_slice()]);
        assert_eq!(bunches.next().await, Ok(Written::default()));
    }

    #[tokio::test]
    async fn a_reader_stops_when_nobody_reads_its_rows() {
        let (feed, bunches) = channel::<Vec<Bson>>();
        drop(bunches);
        assert!(feed.is_abandoned());
        assert!(feed.turn().await.is_none());
    }

    #[tokio::test]
    async fn a_reader_which_is_gone_without_a_last_bunch_is_an_error() {
        let (feed, mut bunches) = channel();
        tokio::spawn(async move {
            if let Some(turn) = feed.turn().await {
                turn.give(rows(BUNCH));
            }
        });
        assert_eq!(bunches.next().await.map(|bunch| bunch.len()), Ok(BUNCH));
        assert!(bunches.next().await.is_err());
    }

    /// Rows with what the forms of JSON write each their own way.
    fn rows_of_every_kind(count: usize) -> Vec<Bson> {
        (0..count)
            .map(|index| {
                let n = i64::try_from(index).unwrap_or(0);
                bson!({
                    "n": n, "at": bson::DateTime::from_millis(1_577_934_245_678 + n), "nothing": Bson::Undefined,
                    "name": format!("row \"{n}\""), "list": [n, Bson::Null],
                })
            })
            .collect()
    }

    #[tokio::test]
    async fn bunches_of_values_are_written_in_the_form_asked_for_each_row_as_its_value_is() {
        for form in [Form::Json, Form::Tagged] {
            let values = Bunches::of(vec![Ok(rows_of_every_kind(BUNCH)), Ok(rows_of_every_kind(2))]);
            let mut out = super::written(values, form);
            for count in [BUNCH, 2] {
                let bunch = out.next().await.expect("a bunch");
                let expected: Vec<Vec<u8>> = rows_of_every_kind(count)
                    .iter()
                    .map(|row| {
                        let mut text = Vec::new();
                        match form {
                            Form::Json => am_value::json::write_bson(&mut text, row),
                            Form::Tagged => am_sandbox::value::write(&mut text, row),
                        }
                        text
                    })
                    .collect();
                let rows: Vec<Vec<u8>> = bunch.rows().map(<[u8]>::to_vec).collect();
                assert_eq!(rows, expected, "{form:?}");
            }
            // The last bunch was not full : nothing comes after it.
            assert_eq!(out.next().await, Ok(Written::default()), "{form:?}");
        }
        // No row at all : one empty bunch, which is the last.
        let mut out = super::written(Bunches::of(vec![Ok(Vec::new())]), Form::Tagged);
        assert_eq!(out.next().await.map(|bunch| bunch.count()), Ok(0));
    }

    #[tokio::test]
    async fn an_error_of_the_values_ends_the_written_rows() {
        let values = Bunches::of(vec![Ok(rows(BUNCH)), Err(Thrown::exception("lost"))]);
        let mut out = super::written(values, Form::Json);
        assert_eq!(out.next().await.map(|bunch| bunch.count()), Ok(BUNCH));
        assert_eq!(out.next().await, Err(Thrown::exception("lost")));
        // A reader which is gone without a last bunch is an error too.
        let (feed, values) = channel();
        tokio::spawn(async move {
            if let Some(turn) = feed.turn().await {
                turn.give(rows(BUNCH));
            }
        });
        let mut out = super::written(values, Form::Tagged);
        assert_eq!(out.next().await.map(|bunch| bunch.count()), Ok(BUNCH));
        assert!(out.next().await.is_err());
    }

    #[tokio::test]
    async fn the_reader_of_the_values_stops_when_nobody_takes_the_written_rows() {
        let (feed, values) = channel();
        let (given, mut counted) = mpsc::unbounded_channel();
        let reader = tokio::spawn(async move {
            while let Some(turn) = feed.turn().await {
                turn.give(rows(BUNCH));
                let _ = given.send(());
            }
        });
        let mut out = super::written(values, Form::Json);
        assert_eq!(out.next().await.map(|bunch| bunch.count()), Ok(BUNCH));
        drop(out);
        // The reader gives what it has room for, and stops : it is not read to the end of a table.
        tokio::time::timeout(std::time::Duration::from_secs(5), reader).await.expect("the reader stops").ok();
        let mut bunches = 0;
        while counted.try_recv().is_ok() {
            bunches += 1;
        }
        assert!(bunches <= 4, "{bunches} bunches were read");
    }

    #[test]
    fn a_bunch_says_when_it_is_complete() {
        let mut bunch = Bunch::new();
        for index in 1..BUNCH {
            assert!(!bunch.add(bson!(i64::try_from(index).unwrap_or(0))), "{index}");
        }
        assert!(bunch.add(bson!(0)));
        assert_eq!(bunch.take().len(), BUNCH);
        assert!(bunch.into_rows().is_empty());
    }
}
