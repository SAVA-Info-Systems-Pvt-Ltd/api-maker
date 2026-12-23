//! How an answer goes to Redis, and what of it is an answer afterwards. One nothing else worked for is sent with plain commands :
//! nobody looks then whether it was overtaken meanwhile, its facts say what it goes by. One whose own code may have changed what
//! it is made of is kept by a script, which finds out.
//!
//! The tests need a Redis (`AM_TEST_REDIS`, `host:port`) : else they do nothing.

use super::away_tests::{answer, begun, keep, kept, redis, server};
use super::gate::Gate;
use super::{
    Answers, CHANGES, CHANGES_SECONDS, Change, INDEX, Looked, META, MOST_COUNTERS, Making, Place, RESET, Stale,
};

/// Begins an answer which is made of rows of other tables too, whose keys start so.
async fn begun_with(answers: &Answers, key: &str, others: &[&str]) -> Box<Making> {
    let making = begun(answers, key).await;
    let others: Vec<String> = others.iter().map(|other| (*other).to_owned()).collect();
    answers.note_tables(&others, &making.made_of).await;
    making
}

/// Somebody wants an answer anew.
async fn begun_anew(answers: &Answers, key: &str) -> Box<Making> {
    match answers.look_up(key.to_owned(), true).await {
        Looked::Nothing(making) => making,
        Looked::Kept(kept) => panic!("{kept:?} is kept"),
    }
}

/// The commands of each trip while an answer is kept.
async fn sent(gate: &Gate, answers: &Answers, making: &Making, body: &str) -> Vec<String> {
    let (trips, ()) = gate.trips_of(answers.put(making, &answer(body))).await;
    trips.into_iter().map(|commands| commands.join(" ")).collect()
}

/// Redis has no more to do for most answers than to hold them : no script runs. What this server changed itself is not even sent.
#[tokio::test]
async fn an_answer_nothing_else_worked_for_is_kept_without_a_script() {
    let Some((redis, account)) = redis() else { return };
    let gate = Gate::to(&redis, &account).await;
    let answers = server(&gate);
    let tables = format!("{account}:instance-api:shop:main");
    let (orders, customers, notes) =
        (format!("{tables}:orders"), format!("{tables}:customers"), format!("{tables}:notes"));
    let key = format!("{orders}:h1");
    let write = async |table: &str| answers.drop_kept(&[format!("{table}:*")], Change::Written(None)).await;
    drop(begun_with(&answers, &key, &[&customers]).await);

    let plain = "MULTI SET SET SADD EXPIRE EXPIRE EXEC";
    let making = begun_with(&answers, &key, &[&customers]).await;
    assert_eq!(sent(&gate, &answers, &making, "one").await, [plain]);
    assert_eq!(kept(&answers, &key).await.as_deref(), Some("one"));
    // Another table is written meanwhile, or a custom API is called.
    write(&orders).await;
    let making = begun_with(&answers, &key, &[&customers]).await;
    write(&notes).await;
    answers.drop_kept(&[format!("{account}:custom-api:report:*")], Change::Called).await;
    assert_eq!(sent(&gate, &answers, &making, "two").await, [plain]);
    assert_eq!(kept(&answers, &key).await.as_deref(), Some("two"));
    // How long everything is there : the counters for longer than any answer, and so is the mark of who wants one anew.
    drop(answers.look_up(format!("{orders}:h2"), true).await);
    let counters = format!("{account}:instance-api:shop{CHANGES}");
    for (name, least) in [
        (key.clone(), 7_190),
        (format!("{key}{META}"), 7_190),
        (format!("{orders}{INDEX}"), 7_190),
        (counters, 86_390),
        (format!("{orders}:h2{RESET}"), 7_200 + 3_590),
    ] {
        let (_, seconds) = answers.text_and_ttl(&name).await.expect("Redis says");
        assert!(seconds.is_some_and(|seconds| (least..least + 11).contains(&seconds)), "{name} : {seconds:?}");
    }

    // One of the tables it is made of is written here meanwhile : it is not sent.
    for table in [&orders, &customers] {
        write(&orders).await;
        let making = begun_with(&answers, &key, &[&customers]).await;
        write(table).await;
        assert_eq!(sent(&gate, &answers, &making, "old").await, [""; 0], "{table}");
        assert_eq!(kept(&answers, &key).await, None, "{table}");
    }
    // Somebody wants it anew meanwhile : that one is kept, whichever of them is done first.
    let old = begun(&answers, &key).await;
    let new = begun_anew(&answers, &key).await;
    assert_eq!(sent(&gate, &answers, &new, "new").await, [plain]);
    assert_eq!(sent(&gate, &answers, &old, "old").await, [""; 0]);
    assert_eq!(kept(&answers, &key).await.as_deref(), Some("new"));

    // Something is dropped of which nobody can say which counters count it : Redis looks.
    write(&orders).await;
    for (what, is_kept) in [("the instance", false), ("another instance", true)] {
        let making = begun_with(&answers, &key, &[&customers]).await;
        let mut stale = Stale::default();
        let of = if is_kept { "crm" } else { "shop" };
        stale.hash(format!("{account}:instance-api:{of}{CHANGES}"));
        answers.tell(&stale, Change::Written(None)).await;
        assert_eq!(sent(&gate, &answers, &making, what).await, ["EVALSHA"], "{what}");
        assert_eq!(kept(&answers, &key).await.is_some(), is_kept, "{what}");
    }
    // Code ran for it.
    write(&orders).await;
    let making = begun_with(&answers, &key, &[&customers]).await;
    making.has_code();
    assert_eq!(sent(&gate, &answers, &making, "with code").await, ["EVALSHA"]);
    assert_eq!(kept(&answers, &key).await.as_deref(), Some("with code"));
    answers.remove(&format!("{account}:*")).await;
}

/// Nobody looks whether another server overtook an answer when it is kept : it is there, and nobody is given it.
#[tokio::test]
async fn an_answer_another_server_overtook_is_none() {
    let Some((redis, account)) = redis() else { return };
    let gate = Gate::to(&redis, &account).await;
    let (one, other) = (server(&gate), server(&gate));
    let tables = format!("{account}:instance-api:shop:main");
    let (orders, customers) = (format!("{tables}:orders"), format!("{tables}:customers"));
    let key = format!("{orders}:h1");
    let is_given = async |wanted: Option<&str>, what: &str| {
        for (server, name) in [(&one, "one"), (&other, "the other one")] {
            assert_eq!(kept(server, &key).await.as_deref(), wanted, "{what} : {name}");
        }
    };
    drop(begun_with(&one, &key, &[&customers]).await);
    let changes = [
        format!("{orders}:*"),
        format!("{customers}:*"),
        format!("{tables}:*"),
        format!("{account}:instance-api:shop:*"),
        format!("{account}:*"),
        "anew".to_owned(),
    ];
    for what in &changes {
        one.remove(&format!("{orders}:*")).await;
        let old = begun_with(&one, &key, &[&customers]).await;
        let also_old = begun_with(&one, &key, &[&customers]).await;
        let new = if what == "anew" {
            begun_anew(&other, &key).await
        } else {
            other.remove(what).await;
            begun_with(&other, &key, &[&customers]).await
        };
        one.put(&old, &answer("old")).await;
        let (there, _) = one.text_and_ttl(&key).await.expect("Redis says");
        assert_eq!(there.as_deref(), Some("old"), "{what} : it was kept for nothing");
        is_given(None, what).await;
        other.put(&new, &answer("new")).await;
        is_given(Some("new"), what).await;
        // It takes the place of the new one : that is made once more, and nobody gets the old one.
        one.put(&also_old, &answer("old")).await;
        is_given(None, what).await;
        let again = begun_with(&one, &key, &[&customers]).await;
        one.put(&again, &answer("again")).await;
        is_given(Some("again"), what).await;
    }
    one.remove(&format!("{account}:*")).await;
}

/// Code worked for an answer until after somebody wanted it anew : it does not take the place of the new one.
#[tokio::test]
async fn an_answer_which_was_made_anew_stays_when_code_is_done_with_an_older_one() {
    let Some((redis, account)) = redis() else { return };
    let gate = Gate::to(&redis, &account).await;
    let (one, other) = (server(&gate), server(&gate));
    let key = format!("{account}:instance-api:shop:main:orders:h1");
    let old = begun(&one, &key).await;
    old.has_code();
    let new = begun_anew(&other, &key).await;
    new.has_code();
    other.put(&new, &answer("new")).await;
    one.put(&old, &answer("old")).await;
    for server in [&one, &other] {
        assert_eq!(kept(server, &key).await.as_deref(), Some("new"));
    }
    one.remove(&format!("{account}:*")).await;
}

/// The counters of an instance were forgotten and begun anew while an answer was made : nobody knows what was changed before
/// that. The answer is none, though nobody but its own code changed anything since.
#[tokio::test]
async fn an_answer_whose_counters_were_begun_anew_meanwhile_is_none() {
    let Some((redis, account)) = redis() else { return };
    let gate = Gate::to(&redis, &account).await;
    let (one, other) = (server(&gate), server(&gate));
    let tables = format!("{account}:instance-api:shop:main");
    let (orders, customers) = (format!("{tables}:orders"), format!("{tables}:customers"));
    let key = format!("{orders}:h1");
    for own_change in [None, Some(&orders), Some(&customers)] {
        let making = begun_with(&one, &key, &[&customers]).await;
        making.has_code();
        let mut stale = Stale::default();
        stale.hash(format!("{account}:instance-api:shop{CHANGES}"));
        other.tell(&stale, Change::Written(None)).await;
        drop(begun_with(&other, &key, &[&customers]).await);
        if let Some(table) = own_change {
            other.drop_kept(&[format!("{table}:*")], Change::Written(Some("h1"))).await;
        }
        one.put(&making, &answer("old")).await;
        for server in [&one, &other] {
            assert_eq!(kept(server, &key).await, None, "{own_change:?}");
        }
    }
    one.remove(&format!("{account}:*")).await;
}

/// A custom API is called which names itself in its list, or which its own code calls : what is being made is kept all the same,
/// and what is kept goes.
#[tokio::test]
async fn an_answer_which_is_being_made_is_kept_over_a_call() {
    let Some((redis, account)) = redis() else { return };
    let gate = Gate::to(&redis, &account).await;
    let (one, other) = (server(&gate), server(&gate));
    let report = format!("{account}:custom-api:report");
    let key = format!("{report}:h1");
    for calls in [&one, &other] {
        let making = begun(&one, &key).await;
        making.has_code();
        calls.drop_kept(&[format!("{report}:*")], Change::Called).await;
        one.put(&making, &answer("made")).await;
        assert_eq!(kept(&other, &key).await.as_deref(), Some("made"));
        calls.drop_kept(&[format!("{report}:*")], Change::Called).await;
        assert_eq!(kept(&other, &key).await, None, "it was called once more");
    }
    one.remove(&format!("{account}:*")).await;
}

/// The counters of an instance are known for a day after the last answer which went by them, was kept or was only begun.
#[tokio::test]
async fn counters_last_as_long_as_somebody_asks_for_them() {
    let Some((redis, account)) = redis() else { return };
    let gate = Gate::to(&redis, &account).await;
    let answers = server(&gate);
    let counters = format!("{account}:instance-api:shop{CHANGES}");
    let mut connection = answers.connection().await.expect("Redis");
    let mut last = async |what: &str| {
        let (_, seconds) = answers.text_and_ttl(&counters).await.expect("Redis says");
        assert!(seconds.is_some_and(|seconds| seconds > CHANGES_SECONDS.cast_signed() - 60), "{what} : {seconds:?}");
        // (Most of the day is over.)
        redis::cmd("EXPIRE").arg(&counters).arg(100).query_async::<()>(&mut connection).await.expect("set");
    };
    let key = |table: &str| format!("{account}:instance-api:shop:main:{table}:h1");
    drop(begun(&answers, &key("orders")).await);
    last("the first answer is begun").await;
    drop(begun(&answers, &key("notes")).await);
    last("one of a table nobody asked for").await;
    for has_code in [false, true] {
        let making = begun(&answers, &key("orders")).await;
        if has_code {
            making.has_code();
        }
        answers.put(&making, &answer("one")).await;
        last(if has_code { "one is kept its code worked for" } else { "one is kept" }).await;
        answers.remove(&key("orders")).await;
    }
    answers.remove(&format!("{account}:*")).await;
}

/// Somebody asks for tables which are not there, always for other ones : the counters of the instance are begun anew before they
/// are too many, and what was made meanwhile is no answer.
#[tokio::test]
async fn an_instance_has_no_counters_without_end() {
    let Some((redis, account)) = redis() else { return };
    let gate = Gate::to(&redis, &account).await;
    let answers = server(&gate);
    let counters = format!("{account}:instance-api:shop{CHANGES}");
    let mut connection = answers.connection().await.expect("Redis");
    let mut many = async |fields: u32| {
        let mut set = redis::cmd("HSET");
        set.arg(&counters);
        for field in 0..fields {
            set.arg(format!("main:nowhere_{field}")).arg("1.1.1 0");
        }
        set.query_async::<()>(&mut connection).await.expect("set");
        drop(begun(&answers, &format!("{account}:instance-api:shop:main:new_{fields}:h1")).await);
        redis::cmd("HLEN").arg(&counters).query_async::<u32>(&mut connection).await.expect("Redis says")
    };
    let key = format!("{account}:instance-api:shop:main:orders:h1");
    let making = begun(&answers, &key).await;
    assert!(many(MOST_COUNTERS - 100).await > MOST_COUNTERS - 100, "there is room");
    assert!(many(MOST_COUNTERS + 1).await < 10, "they are begun anew");
    answers.put(&making, &answer("old")).await;
    assert_eq!(kept(&answers, &key).await, None);
    keep(&answers, &key, "new").await;
    answers.remove(&format!("{account}:*")).await;
}

/// What the code of an answer changes itself is noted with it, whichever of its tables that is and wherever the counters are :
/// it is an answer for every server then, until somebody else changes one of them.
#[tokio::test]
async fn what_the_code_of_an_answer_changed_is_noted_with_it() {
    let Some((redis, account)) = redis() else { return };
    let gate = Gate::to(&redis, &account).await;
    let (one, other) = (server(&gate), server(&gate));
    // (Two of the tables are of an instance whose name comes before the one of the first, and one is of the same.)
    for (what, place, others) in places(&account) {
        let own = place.key("main", "orders");
        let key = format!("{own}:h1");
        let tables: Vec<&str> = [own.as_str()].into_iter().chain(others.iter().map(String::as_str)).collect();
        let write = async |server: &Answers, table: &str, change: Change<'_>| {
            assert!(server.drop_kept(&[format!("{table}:*")], change).await < 3);
        };
        for changed in 0..1_usize << tables.len() {
            let by = |bit: usize| changed & (1 << bit) != 0;
            let making = begun_with(&one, &key, &tables[1..]).await;
            making.has_code();
            for (_, table) in tables.iter().enumerate().filter(|(bit, _)| by(*bit)) {
                write(&other, table, Change::Written(Some("h1"))).await;
            }
            one.put(&making, &answer("with code")).await;
            for (server, name) in [(&one, "one"), (&other, "the other one")] {
                let said = kept(server, &key).await;
                assert_eq!(said.as_deref(), Some("with code"), "{what}, {changed:b} : {name}");
            }
            // Then somebody else changes one of them.
            let table = tables[changed % tables.len()];
            write(&other, table, Change::Written(None)).await;
            assert_eq!(kept(&one, &key).await, None, "{what}, {changed:b} : {table}");
            // Somebody else did so meanwhile.
            let making = begun_with(&one, &key, &tables[1..]).await;
            making.has_code();
            write(&other, table, Change::Written(Some("h1"))).await;
            write(&other, table, Change::Written(Some("h2"))).await;
            one.put(&making, &answer("old")).await;
            assert_eq!(kept(&one, &key).await, None, "{what}, {changed:b} : {table} meanwhile");
        }
    }
    one.remove(&format!("{account}:*")).await;
}

/// A table can be called like the counter of the calls of a custom API : it is a table all the same.
#[tokio::test]
async fn a_table_which_is_called_like_a_counter_of_calls_goes_with_its_writes() {
    let Some((redis, account)) = redis() else { return };
    let gate = Gate::to(&redis, &account).await;
    let answers = server(&gate);
    let tables = format!("{account}:instance-api:shop:main");
    for name in ["@called", "log@called", "acme:@called", "Log@Called"] {
        let table = format!("{tables}:{}", name.replace(':', "%3A"));
        let (key, orders) = (format!("{table}:h1"), format!("{tables}:orders:h1"));
        keep(&answers, &orders, "orders").await;
        for has_code in [false, true] {
            let making = begun(&answers, &key).await;
            if has_code {
                making.has_code();
            }
            answers.drop_kept(&[format!("{table}:*")], Change::Written(None)).await;
            answers.put(&making, &answer("old")).await;
            assert_eq!(kept(&answers, &key).await, None, "{name}, {has_code}");
        }
        keep(&answers, &key, "new").await;
        // Nor does what is kept of the other tables go with it.
        assert_eq!(answers.drop_kept(&[format!("{table}:*")], Change::Written(None)).await, 2, "{name}");
        assert_eq!(kept(&answers, &orders).await.as_deref(), Some("orders"), "{name}");
        answers.remove(&format!("{account}:*")).await;
    }
}

/// Redis takes nothing more : no part of an answer is there without the others.
#[tokio::test]
async fn a_redis_which_is_full_holds_no_part_of_an_answer() {
    let Some((redis, account)) = redis() else { return };
    let gate = Gate::to(&redis, &account).await;
    let answers = server(&gate);
    let table = format!("{account}:instance-api:shop:main:orders");
    let key = format!("{table}:h1");
    drop(begun(&answers, &key).await);
    for has_code in [false, true] {
        let making = begun(&answers, &key).await;
        if has_code {
            making.has_code();
        }
        gate.is_full(true);
        answers.put(&making, &answer("one")).await;
        for name in [key.clone(), format!("{key}{META}"), format!("{table}{INDEX}")] {
            assert_eq!(answers.text_and_ttl(&name).await, Some((None, Some(-2))), "{name}, {has_code}");
        }
        gate.is_full(false);
        answers.put(&making, &answer("one")).await;
        assert_eq!(kept(&answers, &key).await.as_deref(), Some("one"), "{has_code}");
        answers.remove(&format!("{account}:*")).await;
    }
}

/// Where the tables of an answer are : its own place, and what the keys of the answers of the other ones start with.
fn places(account: &str) -> Vec<(&'static str, Place, Vec<String>)> {
    let user = account.rsplit(':').next().unwrap_or_default();
    let key = |instance: &str, table: &str| Place::new(user, instance).key("main", table);
    vec![
        ("one instance", Place::new(user, "shop"), vec![key("shop", "customers")]),
        ("two instances", Place::new(user, "shop"), vec![key("shop", "customers"), key("crm", "cities")]),
        ("another instance", Place::new(user, "crm"), vec![key("shop", "customers")]),
    ]
}
