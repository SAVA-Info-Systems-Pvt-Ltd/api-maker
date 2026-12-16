//! Locks between the processes of an installation (`LockUtilsRedis`).
//!
//! A table whose schema asks for unique values is written by one request at a time : the request which checks
//! that a value is not there yet and then writes it must not be overtaken by another one doing the same. The
//! lock is a key in the Redis of the installation, taken and given back the way Redlock does it on one server,
//! so the processes of the Node.js backend and of this one wait for each other.

use std::time::Duration;

use crate::events::Publisher;

/// How long a lock is held at most, in milliseconds : a request which never gives it back does not hold the
/// table for ever.
const HOLD_MILLIS: u64 = 10_000;
/// The wait before the lock is asked for again is this long, give or take as much, in milliseconds.
const RETRY_MILLIS: u64 = 200;

/// A lock which is held.
#[derive(Debug)]
pub struct Held {
    key: String,
    token: String,
}

/// The key of the lock of a table (`getRedisLockKeySchemaApis`).
#[must_use]
pub fn table_key(user: &str, instance: &str, database: &str, table: &str) -> String {
    format!("AM:important:lock:schema-apis:{user}:{instance}:{database}:{table}")
}

/// Waits until the lock of a key is free, and takes it. `None` when Redis can not be asked : the request goes
/// on without the lock then, as it does in the Node.js backend.
pub async fn take(redis: &Publisher, key: &str) -> Option<Held> {
    take_for(redis, key, Duration::from_millis(HOLD_MILLIS)).await
}

/// [`take`], the lock held for `hold` at most.
pub async fn take_for(redis: &Publisher, key: &str, hold: Duration) -> Option<Held> {
    let mut connection = redis.connection().await?;
    let token = uuid::Uuid::new_v4().simple().to_string();
    let hold = u64::try_from(hold.as_millis()).unwrap_or(u64::MAX);
    loop {
        let taken: redis::RedisResult<Option<String>> =
            redis::cmd("SET").arg(key).arg(&token).arg("NX").arg("PX").arg(hold).query_async(&mut connection).await;
        match taken {
            Ok(Some(_)) => return Some(Held { key: key.to_owned(), token }),
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%error, key, "the lock of a table could not be asked for");
                return None;
            }
        }
        // Somebody else holds it : a moment later, not the same moment as the others who wait.
        let jitter = u64::from(uuid::Uuid::new_v4().as_bytes()[0]) * 2 * RETRY_MILLIS / 255;
        tokio::time::sleep(Duration::from_millis(jitter)).await;
    }
}

/// Does `work` while this process holds the lock of `key` (taken once it is free, for `hold` at most : a process which
/// ends while it holds it does not keep the others waiting for ever), and gives the lock back then. Without Redis
/// `work` is done all the same, as the Node.js backend does it.
pub async fn holding<T>(redis: &Publisher, key: &str, hold: Duration, work: impl Future<Output = T>) -> T {
    let held = take_for(redis, key, hold).await;
    let done = work.await;
    if let Some(held) = held {
        release(redis, held).await;
    }
    done
}

/// Takes the lock of a key for `hold` when it is free, asking `attempts` times at most (Redlock with a count of
/// retries) : `None` when another process holds it, or Redis can not be asked.
pub async fn try_take(redis: &Publisher, key: &str, hold: Duration, attempts: u32) -> Option<Held> {
    let mut connection = redis.connection().await?;
    let token = uuid::Uuid::new_v4().simple().to_string();
    let hold = u64::try_from(hold.as_millis()).unwrap_or(u64::MAX);
    for attempt in 0..attempts.max(1) {
        if attempt > 0 {
            let jitter = u64::from(uuid::Uuid::new_v4().as_bytes()[0]) * 2 * RETRY_MILLIS / 255;
            tokio::time::sleep(Duration::from_millis(jitter)).await;
        }
        let taken: redis::RedisResult<Option<String>> =
            redis::cmd("SET").arg(key).arg(&token).arg("NX").arg("PX").arg(hold).query_async(&mut connection).await;
        match taken {
            Ok(Some(_)) => return Some(Held { key: key.to_owned(), token }),
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%error, key, "a lock could not be asked for");
                return None;
            }
        }
    }
    None
}

/// Claims the work of a moment for this process (`claimCronTick`) : the process which sets the key first does it,
/// the key goes away on its own after `hold`.
pub async fn claim(redis: &Publisher, key: &str, process: &str, hold: Duration) -> bool {
    let Some(mut connection) = redis.connection().await else { return false };
    let hold = u64::try_from(hold.as_millis()).unwrap_or(u64::MAX);
    let reply: redis::RedisResult<Option<String>> =
        redis::cmd("SET").arg(key).arg(process).arg("PX").arg(hold).arg("NX").query_async(&mut connection).await;
    matches!(reply, Ok(Some(said)) if said == "OK")
}

/// Keeps a lock taken for `hold` more, if it is still the one which was taken (`lock.extend`). `false` when it is
/// not.
pub async fn extend(redis: &Publisher, held: &Held, hold: Duration) -> bool {
    const EXTEND: &str = r#"if redis.call("get", KEYS[1]) == ARGV[1] then return redis.call("pexpire", KEYS[1], ARGV[2]) else return 0 end"#;
    let Some(mut connection) = redis.connection().await else { return false };
    let hold = u64::try_from(hold.as_millis()).unwrap_or(u64::MAX);
    let extended: redis::RedisResult<i64> = redis::cmd("EVAL")
        .arg(EXTEND)
        .arg(1)
        .arg(&held.key)
        .arg(&held.token)
        .arg(hold)
        .query_async(&mut connection)
        .await;
    matches!(extended, Ok(1))
}

/// Gives a lock back, if it is still the one which was taken.
pub async fn release(redis: &Publisher, held: Held) {
    const GIVE_BACK: &str =
        r#"if redis.call("get", KEYS[1]) == ARGV[1] then return redis.call("del", KEYS[1]) else return 0 end"#;
    let Some(mut connection) = redis.connection().await else { return };
    let given: redis::RedisResult<i64> =
        redis::cmd("EVAL").arg(GIVE_BACK).arg(1).arg(&held.key).arg(&held.token).query_async(&mut connection).await;
    if let Err(error) = given {
        tracing::warn!(%error, key = held.key, "the lock of a table could not be given back : it expires on its own");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_of_a_lock_is_the_one_of_the_node_backend() {
        assert_eq!(
            table_key("608ea15e890e0c4d20101a4d", "mysql_8", "inventory", "customers"),
            "AM:important:lock:schema-apis:608ea15e890e0c4d20101a4d:mysql_8:inventory:customers"
        );
    }
}
