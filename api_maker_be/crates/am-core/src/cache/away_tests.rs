//! What happens to kept answers when Redis is away for a while, when it was started again, and when another one takes its
//! place. The tests need a Redis (`AM_TEST_REDIS`, `host:port`) : else they do nothing.

use std::time::{Duration, Instant};

use super::gate::Gate;
use super::{Answers, Change, Kept, Looked, MOST_UNTOLD, Making, Place, Stale, counters_of};

pub(super) fn answer(body: &str) -> Kept {
    Kept { body: body.to_owned(), status: Some(200), ..Kept::default() }
}

/// A server whose kept answers are behind a gate.
pub(super) fn server(gate: &Gate) -> Answers {
    let answers = Answers::new(Some(gate.settings()));
    answers.every_write_tells();
    answers
}

pub(super) async fn begun(answers: &Answers, key: &str) -> Box<Making> {
    match answers.look_up(key.to_owned(), false).await {
        Looked::Nothing(making) => making,
        Looked::Kept(kept) => panic!("{key} : {kept:?} is kept"),
    }
}

pub(super) async fn kept(answers: &Answers, key: &str) -> Option<String> {
    match answers.look_up(key.to_owned(), false).await {
        Looked::Kept(kept) => Some(kept.body),
        Looked::Nothing(_) => None,
    }
}

pub(super) async fn keep(answers: &Answers, key: &str, body: &str) {
    let making = begun(answers, key).await;
    answers.put(&making, &answer(body)).await;
    assert_eq!(kept(answers, key).await.as_deref(), Some(body), "{key}");
}

/// Waits until a server found Redis again.
async fn is_there_again(answers: &Answers) {
    let begins = Instant::now();
    while answers.reached.of_answers().await.is_none() {
        assert!(begins.elapsed() < Duration::from_secs(10), "Redis is not found again");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// The Redis of the tests, and an account nobody else has.
pub(super) fn redis() -> Option<(String, String)> {
    let redis = std::env::var("AM_TEST_REDIS").ok().filter(|redis| !redis.is_empty())?;
    Some((redis, format!("AM:temp:user:{}", uuid::Uuid::new_v4().simple())))
}

/// Nobody waits for a Redis which is not there : not who asks for an answer, not who writes, and nobody after the first one
/// who finds that out.
#[tokio::test]
async fn nobody_waits_for_a_redis_which_is_not_there() {
    let Some((redis, account)) = redis() else { return };
    let gate = Gate::to(&redis, &account).await;
    let answers = server(&gate);
    let table = format!("{account}:instance-api:shop:main:orders");
    let key = format!("{table}:h1");
    keep(&answers, &key, "old").await;
    let making = begun(&answers, &format!("{table}:h2")).await;
    gate.shut();
    let begins = Instant::now();
    for _ in 0..200 {
        assert_eq!(kept(&answers, &key).await, None);
        answers.put(&making, &answer("new")).await;
        answers
            .drop_kept(&[format!("{table}:*"), "AM:temp:user:nobody:*:orders:*".to_owned()], Change::Written(None))
            .await;
        answers.read_names(vec![format!("{account}:instance-api:shop{}", super::CHANGES)]).await;
    }
    assert!(begins.elapsed() < Duration::from_secs(1), "{:?}", begins.elapsed());
    gate.open();
    is_there_again(&answers).await;
    keep(&answers, &key, "new").await;
    answers.remove(&format!("{account}:*")).await;

    // One which was never there : only the first ones who ask wait, for the first try.
    gate.shut();
    let answers = server(&gate);
    assert_eq!(kept(&answers, &key).await, None);
    let begins = Instant::now();
    for _ in 0..200 {
        assert_eq!(kept(&answers, &key).await, None);
        answers.drop_kept(&[format!("{table}:*")], Change::Written(None)).await;
    }
    assert!(begins.elapsed() < Duration::from_secs(1), "{:?}", begins.elapsed());
    gate.open();
    is_there_again(&answers).await;
    keep(&answers, &key, "new").await;
    answers.remove(&format!("{account}:*")).await;
}

/// Redis takes connections and answers nobody. The first ones who ask for something wait for what one of them finds out : none of
/// them asks once more by itself, one after the other.
#[tokio::test]
async fn the_first_ones_who_ask_wait_together_for_a_redis_which_says_nothing() {
    let Some((redis, account)) = redis() else { return };
    let waited = async |askers: usize| {
        let gate = Gate::to(&redis, &account).await;
        gate.says_nothing_to("INFO");
        let answers = server(&gate);
        let key = |table: usize| format!("{account}:instance-api:shop:main:t{table}:h1");
        let begins = Instant::now();
        let ask = async |table: usize| kept(&answers, &key(table)).await;
        let said = futures_util::future::join_all((0..askers).map(ask)).await;
        assert!(said.iter().all(Option::is_none), "{said:?}");
        begins.elapsed()
    };
    let (one, many) = tokio::join!(waited(1), waited(6));
    assert!(one > Duration::from_millis(100), "it waits for an answer : {one:?}");
    assert!(many < one * 2, "one waits for {one:?}, six of them for {many:?}");
}

/// A write while Redis can not be reached : it is told of it once it can be, before anybody is given what it holds, whether
/// one table was written meanwhile or more than anybody remembers.
#[tokio::test]
async fn redis_is_told_of_what_it_missed_before_an_answer_of_it_is_given() {
    let Some((redis, account)) = redis() else { return };
    let gate = Gate::to(&redis, &account).await;
    let another_way = Gate::to(&redis, &account).await;
    let (writer, other) = (server(&gate), server(&another_way));
    let table = format!("{account}:instance-api:shop:main:orders");
    let (key, notes) = (format!("{table}:h1"), format!("{account}:instance-api:shop:main:notes:h1"));
    for changes in [1, 3, MOST_UNTOLD + 1] {
        keep(&writer, &key, "old").await;
        keep(&writer, &notes, "notes").await;
        gate.shut();
        let written = Instant::now();
        assert_eq!(writer.drop_kept(&[format!("{table}:*")], Change::Written(None)).await, 0, "Redis is away");
        assert!(written.elapsed() < Duration::from_secs(1), "a write does not wait for it : {:?}", written.elapsed());
        let mut others = Stale::default();
        for n in 1..changes {
            others.group(&format!("{account}:instance-api:shop:main:other_{n}"));
        }
        if !others.is_empty() {
            assert_eq!(writer.tell(&others, Change::Written(None)).await, 0, "Redis is still away");
        }
        assert_eq!(kept(&writer, &key).await, None, "nothing is given while it is away");
        // (Another server, which reaches Redis, can not know yet.)
        assert_eq!(kept(&other, &key).await.as_deref(), Some("old"));

        gate.open();
        // Who asks the server which wrote is never told of what was there before, however soon.
        let begins = Instant::now();
        loop {
            let first = kept(&writer, &key).await;
            assert_eq!(first, None, "{changes} changes, {:?} later", begins.elapsed());
            if kept(&other, &key).await.is_none() {
                break;
            }
            assert!(begins.elapsed() < Duration::from_secs(10), "{changes} changes : another server is not told");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        // What was not written stays, as long as it is remembered what was.
        let is_remembered = changes < MOST_UNTOLD;
        assert_eq!(kept(&other, &notes).await.is_some(), is_remembered, "{changes} changes : the notes");
        // And answers are kept again.
        keep(&writer, &key, "new").await;
        assert_eq!(kept(&other, &key).await.as_deref(), Some("new"));
        writer.remove(&format!("{account}:*")).await;
    }
}

/// A change which reaches the answers of an account, or of everybody (a secret which is saved) : no counter stands for it, so
/// every key is gone through. It is not lost either when Redis is away then, or when the connection breaks half way.
#[tokio::test]
async fn a_change_of_more_than_an_instance_is_not_lost_while_redis_is_away() {
    let Some((redis, account)) = redis() else { return };
    let gate = Gate::to(&redis, &account).await;
    let another_way = Gate::to(&redis, &account).await;
    let (writer, other) = (server(&gate), server(&another_way));
    let keys =
        ["instance-api:shop:main:orders:h1", "custom-api:0123456789abcdef01234567:h1", "system-api:HASH_DATA:h1"]
            .map(|rest| format!("{account}:{rest}"));
    let dropped = ["*", ":*", ":custom-api:*", ":instance-api:shop:*"];
    for (breaks_half_way, end) in [false, true].into_iter().flat_map(|breaks| dropped.map(|end| (breaks, end))) {
        // (All of everybody : the way to Redis of this test leads to one account only.)
        let pattern = if end == "*" { "AM:temp:user*".to_owned() } else { format!("{account}{end}") };
        let what = format!("{pattern}, breaks half way : {breaks_half_way}");
        // (What the change before did not reach is still there.)
        for key in &keys {
            if kept(&writer, key).await.is_none() {
                keep(&writer, key, "old").await;
            }
        }
        if breaks_half_way {
            gate.breaks_at("SCAN");
        } else {
            gate.shut();
        }
        assert_eq!(writer.remove(&pattern).await, 0, "{what}");
        gate.open();
        let is_of_it = |key: &str| key.starts_with(pattern.trim_end_matches('*'));
        let begins = Instant::now();
        loop {
            let mut left = Vec::new();
            for key in keys.iter().filter(|key| is_of_it(key)) {
                assert_eq!(kept(&writer, key).await, None, "{what} : {key}, {:?} later", begins.elapsed());
                left.extend(kept(&other, key).await.map(|_| key));
            }
            if left.is_empty() {
                break;
            }
            assert!(begins.elapsed() < Duration::from_secs(10), "{what} : {left:?} are still given by another server");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        is_there_again(&writer).await;
        // A change of one instance leaves the rest, as it does while Redis is there.
        if end == ":instance-api:shop:*" {
            for key in keys.iter().filter(|key| !is_of_it(key)) {
                assert_eq!(kept(&other, key).await.as_deref(), Some("old"), "{what} : {key}");
            }
        }
    }
    writer.remove(&format!("{account}:*")).await;
}

/// Redis was started again, and holds what it held some time ago : an answer, and counters which say nothing of the changes
/// since. Neither what is kept there nor what was being made is an answer.
#[tokio::test]
async fn what_a_redis_held_before_it_was_started_again_is_no_answer() {
    let Some((redis, account)) = redis() else { return };
    let gate = Gate::to(&redis, &account).await;
    let answers = server(&gate);
    let of = |table: &str| format!("{account}:instance-api:shop:main:{table}:h1");
    let (orders, notes) = (of("orders"), of("notes"));
    keep(&answers, &orders, "old").await;
    let making = begun(&answers, &notes).await;
    gate.start_again().await;
    assert_eq!(kept(&answers, &orders).await, None, "the connection is lost");
    is_there_again(&answers).await;
    assert_eq!(kept(&answers, &orders).await, None, "what it held");
    answers.put(&making, &answer("old")).await;
    assert_eq!(kept(&answers, &notes).await, None, "what was being made");
    keep(&answers, &orders, "new").await;
    keep(&answers, &notes, "new").await;
    // A server which starts later finds the run it knows : everything stays.
    let later = server(&gate);
    assert_eq!(kept(&later, &orders).await.as_deref(), Some("new"));
    // The connection broke, and Redis is the same as before.
    gate.shut();
    assert_eq!(kept(&answers, &orders).await, None);
    gate.open();
    is_there_again(&answers).await;
    assert_eq!(kept(&answers, &orders).await.as_deref(), Some("new"), "it is given again");
    answers.remove(&format!("{account}:*")).await;
}

/// A table was written while Redis was away, and Redis knows no script by its number once it is back : most of the time it is
/// away because it is started again. It is told all the same, and answers are kept again.
#[tokio::test]
async fn a_redis_which_knows_no_script_any_more_is_told_of_what_it_missed() {
    for why in ["it was started again", "it forgot its scripts", "it takes no number"] {
        let Some((redis, account)) = redis() else { return };
        let gate = Gate::to(&redis, &account).await;
        let another_way = Gate::to(&redis, &account).await;
        let (writer, other) = (server(&gate), server(&another_way));
        let table = format!("{account}:instance-api:shop:main:orders");
        let key = format!("{table}:h1");
        keep(&writer, &key, "old").await;
        gate.shut();
        assert_eq!(writer.drop_kept(&[format!("{table}:*")], Change::Written(None)).await, 0, "{why} : it is away");
        assert_eq!(kept(&other, &key).await.as_deref(), Some("old"), "{why} : another server can not know yet");
        match why {
            "it was started again" => gate.start_again().await,
            "it forgot its scripts" => gate.forgot_scripts(true),
            _ => gate.takes_only_texts(),
        }
        gate.open();
        is_there_again(&writer).await;
        assert_eq!(kept(&other, &key).await, None, "{why} : it was told");
        keep(&writer, &key, "new").await;
        writer.remove(&format!("{account}:*")).await;
    }
}

/// The memory of Redis is full : it takes no write but the ones which free some. What a write makes old goes all the same, and
/// the other answers are given.
#[tokio::test]
async fn a_redis_whose_memory_is_full_gives_no_old_answer() {
    let Some((redis, account)) = redis() else { return };
    let gate = Gate::to(&redis, &account).await;
    let answers = server(&gate);
    let of = |table: &str| format!("{account}:instance-api:shop:main:{table}:h1");
    let (orders, notes) = (of("orders"), of("notes"));
    keep(&answers, &orders, "old").await;
    keep(&answers, &notes, "notes").await;
    let making = begun(&answers, &of("visits")).await;
    // (Another server knows nothing of what this one writes but what Redis tells it.)
    let other = server(&gate);
    let also_making = begun(&other, &of("visits")).await;
    gate.is_full(true);
    for table in ["orders", "visits"] {
        let written = format!("{account}:instance-api:shop:main:{table}:*");
        answers.drop_kept(&[written], Change::Written(None)).await;
    }
    assert_eq!(kept(&answers, &orders).await, None);
    assert_eq!(kept(&answers, &notes).await.as_deref(), Some("notes"));
    gate.is_full(false);
    for (server, making) in [(&answers, making), (&other, also_making)] {
        server.put(&making, &answer("old")).await;
        assert_eq!(kept(&answers, &of("visits")).await, None, "what was being made");
    }
    assert_eq!(kept(&answers, &orders).await, None);
    keep(&answers, &orders, "new").await;
    answers.remove(&format!("{account}:*")).await;
}

/// The scripts among the commands of some trips, by the command each was run with.
fn scripts_of(trips: Vec<Vec<String>>) -> Vec<String> {
    trips.into_iter().flatten().filter(|command| command.starts_with("EVAL")).collect()
}

/// A script goes to Redis with its text only when Redis does not know it by its number : the first time, and once Redis was
/// started again or forgot its scripts. It does the same either way.
#[tokio::test]
async fn a_script_is_sent_whole_only_to_a_redis_which_does_not_know_it() {
    let Some((redis, account)) = redis() else { return };
    let (gate, other) = (Gate::to(&redis, &account).await, Gate::to(&redis, &account).await);
    let answers = server(&gate);
    // An answer of a table nobody asked for before is made with the help of code and kept, the table is written, and the answer
    // is none any more.
    let everything = async |gate: &Gate, body: &str| {
        let table = format!("{account}:instance-api:shop:main:{}", uuid::Uuid::new_v4().simple());
        let key = format!("{table}:h1");
        let keep = async {
            let making = begun(&answers, &key).await;
            making.has_code();
            answers.put(&making, &answer(body)).await;
            assert_eq!(kept(&answers, &key).await.as_deref(), Some(body), "{key}");
        };
        let (kept_so, ()) = gate.trips_of(keep).await;
        let (dropped_so, dropped) =
            gate.trips_of(answers.drop_kept(&[format!("{table}:*")], Change::Written(None))).await;
        assert!(dropped > 0);
        assert_eq!(kept(&answers, &key).await, None, "{body}");
        (scripts_of(kept_so), scripts_of(dropped_so))
    };
    let begins_and_keeps =
        |each: &[&str]| -> Vec<String> { [each, each].concat().into_iter().map(str::to_owned).collect() };
    // (Nobody ran them on this Redis, or somebody did.)
    everything(&gate, "first").await;
    for round in 0..3 {
        for (forgot, sent) in [(false, &["EVALSHA"][..]), (true, &["EVALSHA", "EVAL"])] {
            gate.forgot_scripts(forgot);
            let (kept_so, dropped_so) = everything(&gate, &format!("{round} {forgot}")).await;
            assert_eq!(kept_so, begins_and_keeps(sent), "{round} {forgot}");
            assert_eq!(dropped_so, sent, "{round} {forgot}");
        }
    }
    // Something like Redis which has no such command : it is asked once.
    gate.forgot_scripts(false);
    gate.takes_only_texts();
    let (kept_so, dropped_so) = everything(&gate, "in full").await;
    assert_eq!(kept_so, ["EVALSHA", "EVAL", "EVAL"]);
    assert_eq!(dropped_so, ["EVAL"]);
    let (kept_so, dropped_so) = everything(&gate, "in full again").await;
    assert_eq!((kept_so, dropped_so), (begins_and_keeps(&["EVAL"]), vec!["EVAL".to_owned()]));
    // Another one takes its place.
    assert!(answers.use_root(Some(other.settings())));
    is_there_again(&answers).await;
    let (kept_so, dropped_so) = everything(&other, "elsewhere").await;
    assert_eq!((kept_so, dropped_so), (begins_and_keeps(&["EVALSHA"]), vec!["EVALSHA".to_owned()]));
    answers.remove(&format!("{account}:*")).await;
}

/// A process which does not know (any more) who asks for which tables asks that once, and then tells nobody of a table nobody asks
/// for. What another process asked for meanwhile it finds.
#[tokio::test]
async fn who_does_not_know_who_asks_for_a_table_asks_that_once() {
    let Some((redis, account)) = redis() else { return };
    let (gate, another_way) = (Gate::to(&redis, &account).await, Gate::to(&redis, &account).await);
    let (answers, other) = (Answers::new(Some(gate.settings())), server(&another_way));
    let lease = Duration::from_millis(400);
    answers.go_by_what_is_known_for(lease);
    let place = |instance: &str| Place::new(account.strip_prefix("AM:temp:user:").expect("an account"), instance);
    let written = |tables: &[(&str, &str)]| {
        let mut stale = Stale::default();
        for (instance, table) in tables {
            stale.table(&place(instance), "main", table);
        }
        stale
    };
    let ask = async |tables: &[(&str, &str)]| {
        let (trips, nobody) = gate.trips_of(answers.nobody_asks_by_now(&written(tables))).await;
        (nobody, trips.concat(), trips.len())
    };
    let names = |names: &[&str]| -> Vec<String> { names.iter().map(|name| (*name).to_owned()).collect() };
    // (The first question of a connection takes more.)
    assert_eq!(kept(&answers, &format!("{account}:instance-api:shop:main:orders:h1")).await, None);

    // One question for all the instances a write reaches.
    let both = [("shop", "notes"), ("crm", "notes")];
    assert_eq!(ask(&both).await, (true, names(&["HGET", "HKEYS", "HGET", "HKEYS"]), 1), "it does not know");
    assert_eq!(ask(&both).await, (true, Vec::new(), 0), "it knows");
    assert_eq!(ask(&[("shop", "orders")]).await, (false, Vec::new(), 0), "somebody asks for them");
    tokio::time::sleep(lease).await;
    assert_eq!(ask(&both).await, (true, names(&["HGET", "HGET"]), 1), "it knew that some time ago");
    assert_eq!(ask(&both).await, (true, Vec::new(), 0));

    // Another server asks for one of them : this one finds that with its next question.
    keep(&other, &format!("{account}:instance-api:crm:main:notes:h1"), "notes").await;
    assert_eq!(ask(&both).await, (true, Vec::new(), 0), "what is kept now holds what was written before");
    tokio::time::sleep(lease).await;
    assert_eq!(ask(&both).await, (false, names(&["HGET", "HGET", "HGET", "HKEYS"]), 2));
    assert_eq!(ask(&both).await, (false, Vec::new(), 0));
    assert_eq!(ask(&[("shop", "notes")]).await, (true, Vec::new(), 0));

    // Redis does not say : it is told, once it can be.
    tokio::time::sleep(lease).await;
    gate.shut();
    assert!(!ask(&[("shop", "notes")]).await.0);
    gate.open();
    is_there_again(&answers).await;
    assert!(ask(&[("shop", "notes")]).await.0);
    // Every write tells.
    answers.every_write_tells();
    assert_eq!(ask(&[("shop", "notes")]).await, (false, Vec::new(), 0));
    answers.remove(&format!("{account}:*")).await;
}

/// The root user names another Redis, and later the first one again : what was written meanwhile was told to the other one.
#[tokio::test]
async fn what_a_redis_held_when_another_one_took_its_place_is_no_answer() {
    let Some((redis, account)) = redis() else { return };
    let (_, elsewhere) = self::redis().expect("a Redis");
    let first = Gate::to(&redis, &account).await;
    let second = Gate::to_one_which_calls(&redis, &account, &elsewhere).await;
    let answers = server(&first);
    let table = format!("{account}:instance-api:shop:main:orders");
    let key = format!("{table}:h1");
    keep(&answers, &key, "old").await;

    assert!(answers.use_root(Some(second.settings())));
    is_there_again(&answers).await;
    keep(&answers, &key, "in the other one").await;
    assert!(answers.drop_kept(&[format!("{table}:*")], Change::Written(None)).await > 0);
    // (The one which was left is told that it is, a moment later.)
    let counters = counters_of(&key).expect("a table");
    let mut direct = am_meta::events::client("127.0.0.1", first.settings().nodes[0].port, "")
        .expect("a client")
        .get_multiplexed_async_connection()
        .await
        .expect("a connection");
    let begins = Instant::now();
    while redis::cmd("EXISTS").arg(&*counters[0].0).query_async::<bool>(&mut direct).await.expect("Redis says") {
        assert!(begins.elapsed() < Duration::from_secs(5), "its counters are still there");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(answers.use_root(None), "the one of the settings again");
    is_there_again(&answers).await;
    assert_eq!(kept(&answers, &key).await, None);
    keep(&answers, &key, "new").await;
    answers.remove(&format!("{account}:*")).await;
    assert!(answers.use_root(Some(second.settings())));
    is_there_again(&answers).await;
    answers.remove(&format!("{account}:*")).await;
}

/// The Redis which is left could not be told that it is : it was away. When it is named again it holds an answer of before, and
/// counters which say nothing of what was written since. Nobody is given that answer, not at once either.
#[tokio::test]
async fn a_redis_which_could_not_be_told_that_it_was_left_gives_no_old_answer() {
    let Some((redis, account)) = redis() else { return };
    let (_, elsewhere) = self::redis().expect("a Redis");
    let first = Gate::to(&redis, &account).await;
    let second = Gate::to_one_which_calls(&redis, &account, &elsewhere).await;
    let answers = server(&first);
    let table = format!("{account}:instance-api:shop:main:orders");
    let key = format!("{table}:h1");
    keep(&answers, &key, "old").await;

    first.shut();
    assert!(answers.use_root(Some(second.settings())));
    is_there_again(&answers).await;
    keep(&answers, &key, "in the other one").await;
    assert!(answers.drop_kept(&[format!("{table}:*")], Change::Written(None)).await > 0);
    first.open();
    let another_way = Gate::to(&redis, &account).await;
    assert_eq!(kept(&server(&another_way), &key).await.as_deref(), Some("old"), "it is still there");

    assert!(answers.use_root(None), "the one of the settings again");
    let begins = Instant::now();
    loop {
        assert_eq!(kept(&answers, &key).await, None, "{:?} later", begins.elapsed());
        if answers.reached.of_answers().await.is_some() {
            break;
        }
        assert!(begins.elapsed() < Duration::from_secs(10), "it is not used again");
        tokio::task::yield_now().await;
    }
    assert_eq!(kept(&answers, &key).await, None, "once it is used again");
    keep(&answers, &key, "new").await;
    answers.remove(&format!("{account}:*")).await;
}

/// The root user names another Redis. A server which has not heard of that yet tells the old one what it wrote : an answer another
/// server keeps in the new one meanwhile goes all the same, a moment later.
#[tokio::test]
async fn what_is_told_to_the_redis_which_is_left_counts_in_the_one_which_takes_its_place() {
    let Some((redis, account)) = redis() else { return };
    let (_, elsewhere) = self::redis().expect("a Redis");
    let first = Gate::to(&redis, &account).await;
    let second = Gate::to_one_which_calls(&redis, &account, &elsewhere).await;
    let (answers, late) = (server(&first), server(&first));
    let table = format!("{account}:instance-api:shop:main:orders");
    let key = format!("{table}:h1");
    keep(&late, &key, "in the old one").await;

    assert!(answers.use_root(Some(second.settings())));
    is_there_again(&answers).await;
    keep(&answers, &key, "old").await;
    late.drop_kept(&[format!("{table}:*")], Change::Written(None)).await;
    let begins = Instant::now();
    while kept(&answers, &key).await.is_some() {
        assert!(begins.elapsed() < super::ONCE_MORE_AFTER + Duration::from_secs(5), "it is still there");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    keep(&answers, &key, "new").await;
    answers.remove(&format!("{account}:*")).await;
    late.remove(&format!("{account}:*")).await;
}

/// A server, or the agent of a runner, starts with the Redis the root user named long ago : what the others keep there stays.
#[tokio::test]
async fn a_process_which_starts_leaves_what_the_others_keep() {
    let Some((redis, account)) = redis() else { return };
    let (gate, another_way) = (Gate::to(&redis, &account).await, Gate::to(&redis, &account).await);
    let other = server(&another_way);
    let key = format!("{account}:instance-api:shop:main:orders:h1");
    keep(&other, &key, "kept").await;

    let starts = Answers::new(None);
    let (trips, ()) = gate
        .trips_of(async {
            assert!(starts.begin_with_root(Some(gate.settings())));
            assert_eq!(kept(&starts, &key).await.as_deref(), Some("kept"), "at once");
            tokio::time::sleep(super::ONCE_MORE_AFTER + Duration::from_millis(500)).await;
            assert_eq!(kept(&starts, &key).await.as_deref(), Some("kept"), "a while later");
        })
        .await;
    assert!(!trips.concat().iter().any(|command| command == "SCAN"), "{trips:?}");
    assert_eq!(kept(&other, &key).await.as_deref(), Some("kept"), "for the others");
    other.remove(&format!("{account}:*")).await;
}

/// A server reads which Redis the root user named, when it starts and each time his settings are saved : the first time it leaves
/// what is kept there, and one which is named later is none whose answers are given.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_goes_by_the_redis_the_root_user_names() {
    let Some((redis, account)) = redis() else { return };
    let (_, elsewhere) = self::redis().expect("a Redis");
    let first = Gate::to(&redis, &account).await;
    let second = Gate::to_one_which_calls(&redis, &account, &elsewhere).await;
    let secret = ("am__passDBEncryptDecrypt", crate::testing::DB_KEY);
    let (app, _root) = crate::testing::app_on_store_with("redis_of_the_root", &[secret]).await.expect("an application");
    let settings = app.meta.database().collection::<bson::Document>(crate::app::collection::ROOT_USER_SETTINGS);
    let names = async |gate: Option<&Gate>, more: i32| {
        let of =
            |gate: &Gate| am_crypto::fixed_iv::encrypt(&gate.as_a_variable(), crate::testing::DB_KEY).expect("a text");
        let named = gate.map(of).unwrap_or_default();
        let saved = bson::doc! { "active": true, "externalRedisSettingsJsonString": named, "more": more };
        settings.delete_many(bson::Document::new()).await.expect("removed");
        settings.insert_one(saved).await.expect("saved");
        // (That is heard : the server reads them by itself, too.)
        app.meta.cache().invalidate(crate::app::collection::ROOT_USER_SETTINGS);
        super::follow_root_settings(&app).await;
    };
    let (of_first, of_second) = (server(&first), server(&second));
    let key = format!("{account}:instance-api:shop:main:orders:h1");
    keep(&of_first, &key, "kept by another server").await;
    keep(&of_second, &key, "kept long ago").await;

    assert!(!app.answers.is_configured(), "its settings name none");
    names(Some(&first), 1).await;
    assert_eq!(kept(&app.answers, &key).await.as_deref(), Some("kept by another server"), "it starts");
    names(Some(&first), 2).await;
    assert_eq!(kept(&app.answers, &key).await.as_deref(), Some("kept by another server"), "something else was saved");
    names(Some(&second), 3).await;
    let begins = Instant::now();
    while app.answers.reached.of_answers().await.is_none() {
        assert_eq!(kept(&app.answers, &key).await, None, "{:?} later", begins.elapsed());
        assert!(begins.elapsed() < Duration::from_secs(10), "it is not used");
    }
    assert_eq!(kept(&app.answers, &key).await, None, "another one is used");
    keep(&app.answers, &key, "new").await;
    names(None, 4).await;
    assert!(!app.answers.is_configured() && kept(&app.answers, &key).await.is_none(), "none is named");
    of_first.remove(&format!("{account}:*")).await;
    of_second.remove(&format!("{account}:*")).await;
}

/// Somebody who can not wait for Redis has a change to tell. Until Redis knows of it this process gives no answer, though Redis
/// is there.
#[tokio::test]
async fn an_answer_is_none_from_the_moment_on_a_change_is_to_be_told_later() {
    let Some((redis, account)) = redis() else { return };
    let gate = Gate::to(&redis, &account).await;
    let answers = server(&gate);
    let table = format!("{account}:instance-api:shop:main:orders");
    let key = format!("{table}:h1");
    keep(&answers, &key, "old").await;
    let mut stale = Stale::default();
    stale.group(&table);
    let current = answers.reached.current();
    // (A thread which has no runtime : nobody looks for Redis yet.)
    std::thread::scope(|scope| scope.spawn(|| answers.reached.tell_later(&current, stale)).join().expect("told"));
    for _ in 0..3 {
        assert_eq!(kept(&answers, &key).await, None, "Redis does not know yet");
    }
    answers.reached.look_out(&current);
    is_there_again(&answers).await;
    assert_eq!(kept(&answers, &key).await, None, "it knows now");
    keep(&answers, &key, "new").await;
    answers.remove(&format!("{account}:*")).await;
}

#[test]
fn a_gate_knows_what_goes_through_it() {
    let asked = b"*2\r\n$4\r\nHGET\r\n$4\r\na\r\nb\r\n*1\r\n$4\r\ntime\r\n*2\r\n$3\r\nGET\r\n$5\r\nab";
    assert_eq!(super::gate::commands_in(asked), (vec!["HGET".to_owned(), "TIME".to_owned()], 38));
    assert_eq!(super::gate::commands_in(b"*2\r\n$4\r\nHG"), (Vec::new(), 0));
}
