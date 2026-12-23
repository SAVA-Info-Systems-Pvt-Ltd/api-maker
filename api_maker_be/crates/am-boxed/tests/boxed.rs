//! `#[boxed]` : the function takes, gives and drops what the `async fn` it is written as does.

use std::future::Future;
use std::pin::{Pin, pin};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, Waker};

use am_boxed::boxed;

type Boxed<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What a future which waits for nothing gives.
fn given<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("it waits"),
    }
}

/// Two references of their own lifetimes, and a pattern.
#[boxed]
async fn joined(one: &str, other: &mut Vec<String>, (times, _): (usize, u8)) -> usize {
    other.push(one.repeat(times));
    other.len()
}

/// A writer which holds a reference : its lifetime stays its own.
struct Writer<'a>(&'a mut String);

#[boxed]
async fn written(writer: &mut Writer<'_>, mut text: String) {
    text.push('.');
    writer.0.push_str(&text);
}

#[boxed]
async fn first(of: &[String]) -> Option<&String> {
    of.first()
}

#[boxed]
async fn asked<'a>(names: &'a [&'static str], wanted: &(dyn Fn(&str) -> bool + Sync)) -> Option<&'a str> {
    names.iter().copied().find(|name| wanted(name))
}

struct Shelf {
    books: Vec<String>,
}

impl Shelf {
    /// Of `self`, whatever else it takes.
    #[boxed]
    async fn book(&self, named: &str) -> Option<&str> {
        self.books.iter().map(String::as_str).find(|book| *book == named)
    }

    #[boxed]
    async fn put(&mut self, book: &str) -> &mut Self {
        self.books.push(book.to_owned());
        self
    }
}

#[test]
fn it_takes_and_gives_what_the_async_fn_does() {
    let mut list = Vec::new();
    let one = String::from("ab");
    let future: Boxed<'_, usize> = joined(&one, &mut list, (2, 0));
    assert_eq!(given(future), 1);
    assert_eq!(list, ["abab"]);
    assert_eq!(given(first(&list)).map(String::as_str), Some("abab"));

    let mut text = String::new();
    let mut writer = Writer(&mut text);
    given(written(&mut writer, "One".to_owned()));
    given(written(&mut writer, " Two".to_owned()));
    assert_eq!(text, "One. Two.");

    let names = ["ab", "cd"];
    // What it gives lives as long as the names, not as long as the other argument.
    let found = given(asked(&names, &|name| name.starts_with('c')));
    assert_eq!(found, Some("cd"));

    let mut shelf = Shelf { books: Vec::new() };
    given(shelf.put("Emma")).books.push("Ulysses".to_owned());
    let book = given(shelf.book(&String::from("Emma")));
    assert_eq!(book, Some("Emma"));
}

static DROPPED: AtomicUsize = AtomicUsize::new(0);

struct Guard;

impl Drop for Guard {
    fn drop(&mut self) {
        DROPPED.fetch_add(1, Ordering::SeqCst);
    }
}

/// A guard nothing uses is held until the function ended, as an async fn holds it.
#[boxed]
async fn guarded(_guard: Guard, _: Guard) -> usize {
    std::future::ready(()).await;
    DROPPED.load(Ordering::SeqCst)
}

#[test]
fn an_argument_which_is_not_used_is_held_until_it_ends() {
    let future = guarded(Guard, Guard);
    assert_eq!(DROPPED.load(Ordering::SeqCst), 0, "nothing ran yet");
    assert_eq!(given(future), 0, "both are held while it runs");
    assert_eq!(DROPPED.load(Ordering::SeqCst), 2);
}
