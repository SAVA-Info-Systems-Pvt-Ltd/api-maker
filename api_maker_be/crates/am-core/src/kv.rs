//! Keys and values in the Redis of the installation (`DH.redisInternal`, `RedisUtils.getValue / setValue /
//! removeKeys`) : what the processes keep for a while and share, a captcha, a challenge of a second factor of a
//! sign in, a counter of failures.
//!
//! What can not be asked of Redis is told as nothing there : a value which is not found, a write which did not
//! happen. The callers decide what that means for their request, as the Node.js backend leaves it to them.

use std::time::Duration;

use crate::app::App;

/// How long a question to Redis may take before it counts as not answered.
const PATIENCE: Duration = Duration::from_secs(10);

/// The prefix of the keys which are kept for a while only (`keyPrefixTempInternal`).
pub const TEMP_INTERNAL: &str = "AM:temp:internal";

/// The value of a key. `None` when the key is not there or Redis can not be asked.
pub async fn get(app: &App, key: &str) -> Option<String> {
    let mut connection = app.events.connection().await?;
    let mut command = redis::cmd("GET");
    command.arg(key);
    match tokio::time::timeout(PATIENCE, command.query_async::<Option<String>>(&mut connection)).await {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => {
            tracing::warn!(%error, key, "a key of the Redis of the installation could not be read");
            None
        }
        Err(_) => None,
    }
}

/// Sets the value of a key, for `ttl_seconds` when that is more than 0, else for good. `false` when Redis did
/// not take it.
pub async fn set(app: &App, key: &str, value: &str, ttl_seconds: u64) -> bool {
    let Some(mut connection) = app.events.connection().await else { return false };
    let mut command = redis::cmd("SET");
    command.arg(key).arg(value);
    if ttl_seconds > 0 {
        command.arg("EX").arg(ttl_seconds);
    }
    match tokio::time::timeout(PATIENCE, command.query_async::<()>(&mut connection)).await {
        Ok(Ok(())) => true,
        Ok(Err(error)) => {
            tracing::warn!(%error, key, "a key of the Redis of the installation could not be written");
            false
        }
        Err(_) => false,
    }
}

/// The bytes of a key, for what is no text : a piece of a package. `None` when the key is not there or Redis can not be
/// asked.
pub async fn get_bytes(app: &App, key: &str) -> Option<Vec<u8>> {
    let mut connection = app.events.connection().await?;
    let mut command = redis::cmd("GET");
    command.arg(key);
    match tokio::time::timeout(PATIENCE, command.query_async::<Option<Vec<u8>>>(&mut connection)).await {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => {
            tracing::warn!(%error, key, "a key of the Redis of the installation could not be read");
            None
        }
        Err(_) => None,
    }
}

/// Sets the bytes of a key for `ttl_seconds`. `false` when Redis did not take them.
pub async fn set_bytes(app: &App, key: &str, value: &[u8], ttl_seconds: u64) -> bool {
    let Some(mut connection) = app.events.connection().await else { return false };
    let mut command = redis::cmd("SET");
    command.arg(key).arg(value).arg("EX").arg(ttl_seconds);
    match tokio::time::timeout(PATIENCE, command.query_async::<()>(&mut connection)).await {
        Ok(Ok(())) => true,
        Ok(Err(error)) => {
            tracing::warn!(%error, key, "a key of the Redis of the installation could not be written");
            false
        }
        Err(_) => false,
    }
}

/// How many bytes each key holds (`STRLEN`, 0 for a key which is not there), all of them in one trip, in their order.
/// Empty when Redis can not be asked.
pub async fn lengths(app: &App, keys: &[String]) -> Vec<usize> {
    if keys.is_empty() {
        return Vec::new();
    }
    let Some(mut connection) = app.events.connection().await else { return Vec::new() };
    let mut all = redis::pipe();
    for key in keys {
        all.cmd("STRLEN").arg(key);
    }
    match tokio::time::timeout(PATIENCE, all.query_async::<Vec<usize>>(&mut connection)).await {
        Ok(Ok(answers)) => answers,
        Ok(Err(error)) => {
            tracing::warn!(%error, "the lengths of keys of the Redis of the installation could not be read");
            Vec::new()
        }
        Err(_) => Vec::new(),
    }
}

/// Sets the value of a key which is there, for `ttl_seconds` when that is more than 0 (`SET … XX`) : a key which
/// was removed meanwhile is not made again by who read it before. `false` when the key is not there, or Redis did
/// not take the value.
pub async fn replace(app: &App, key: &str, value: &str, ttl_seconds: u64) -> bool {
    let Some(mut connection) = app.events.connection().await else { return false };
    let mut command = redis::cmd("SET");
    command.arg(key).arg(value).arg("XX");
    if ttl_seconds > 0 {
        command.arg("EX").arg(ttl_seconds);
    }
    match tokio::time::timeout(PATIENCE, command.query_async::<Option<String>>(&mut connection)).await {
        Ok(Ok(taken)) => taken.is_some(),
        Ok(Err(error)) => {
            tracing::warn!(%error, key, "a key of the Redis of the installation could not be written");
            false
        }
        Err(_) => false,
    }
}

/// Removes keys. Nothing happens for keys which are not there.
pub async fn remove(app: &App, keys: &[&str]) {
    if keys.is_empty() {
        return;
    }
    let Some(mut connection) = app.events.connection().await else { return };
    let mut command = redis::cmd("DEL");
    for key in keys {
        command.arg(*key);
    }
    if let Ok(Err(error)) = tokio::time::timeout(PATIENCE, command.query_async::<i64>(&mut connection)).await {
        tracing::warn!(%error, "keys of the Redis of the installation could not be removed");
    }
}

/// Keeps a value which was made from what was there before, unless the key was written meanwhile : `KEYS` the key and the
/// one which says by which writing it was written last, `ARGV` the value, how long it is kept, and the writing it was made
/// after.
const KEEP_MADE: &str = "
if (redis.call('GET', KEYS[2]) or '') ~= ARGV[3] then return 0 end
redis.call('SET', KEYS[1], ARGV[1], 'EX', ARGV[2])
return 1";

/// How long a key says by which writing it was written last : longer than anything which is made takes.
const WRITTEN_FOR: u64 = 3_600;

/// Writes a key which others make too ([`keep_made`]), for `ttl_seconds`, or removes it (`None`) : what is being made for it
/// is not kept any more. `written` is the key which says so. `false` when Redis did not take it.
pub async fn write_made(app: &App, key: &str, written: &str, value: Option<(&str, u64)>) -> bool {
    let Some(mut connection) = app.events.connection().await else { return false };
    let mut both = redis::pipe();
    both.atomic();
    match value {
        Some((value, ttl_seconds)) => both.cmd("SET").arg(key).arg(value).arg("EX").arg(ttl_seconds).ignore(),
        None => both.cmd("DEL").arg(key).ignore(),
    };
    let writing = uuid::Uuid::new_v4().simple().to_string();
    both.cmd("SET").arg(written).arg(writing).arg("EX").arg(WRITTEN_FOR).ignore();
    match tokio::time::timeout(PATIENCE, both.query_async::<()>(&mut connection)).await {
        Ok(Ok(())) => true,
        Ok(Err(error)) => {
            tracing::warn!(%error, key, "a key of the Redis of the installation could not be written");
            false
        }
        Err(_) => false,
    }
}

/// Keeps what was made for a key nobody found anything under, for `ttl_seconds` : not when the key was written
/// ([`write_made`]) after `writing`, which is what `written` said when it was begun. `false` when it is not kept.
pub async fn keep_made(app: &App, key: &str, written: &str, writing: &str, value: &str, ttl_seconds: u64) -> bool {
    let Some(mut connection) = app.events.connection().await else { return false };
    let mut keep = redis::cmd("EVAL");
    keep.arg(KEEP_MADE).arg(2).arg(key).arg(written).arg(value).arg(ttl_seconds).arg(writing);
    match tokio::time::timeout(PATIENCE, keep.query_async::<i64>(&mut connection)).await {
        Ok(Ok(kept)) => kept == 1,
        Ok(Err(error)) => {
            tracing::warn!(%error, key, "a key of the Redis of the installation could not be written");
            false
        }
        Err(_) => false,
    }
}

/// Gives keys `ttl_seconds` to live from now on (`EXPIRE`), all of them in one trip : for each key, in their order,
/// whether it was there to be given them. Empty when Redis can not be asked.
pub async fn expire(app: &App, keys: &[String], ttl_seconds: u64) -> Vec<bool> {
    if keys.is_empty() {
        return Vec::new();
    }
    let Some(mut connection) = app.events.connection().await else { return Vec::new() };
    let mut all = redis::pipe();
    for key in keys {
        all.cmd("EXPIRE").arg(key).arg(ttl_seconds);
    }
    match tokio::time::timeout(PATIENCE, all.query_async::<Vec<i64>>(&mut connection)).await {
        Ok(Ok(answers)) => answers.into_iter().map(|answer| answer == 1).collect(),
        Ok(Err(error)) => {
            tracing::warn!(%error, "keys of the Redis of the installation could not be given more time");
            Vec::new()
        }
        Err(_) => Vec::new(),
    }
}

/// The value of a key, taken : the key is removed by the question which reads it (`MULTI`, `GET`, `DEL`, `EXEC`), so
/// of several who ask at the same time one gets the value and the others nothing. For what may be used once : a
/// captcha. `None` when the key is not there or Redis can not be asked.
pub async fn take(app: &App, key: &str) -> Option<String> {
    let mut connection = app.events.connection().await?;
    let mut both = redis::pipe();
    both.atomic().cmd("GET").arg(key).cmd("DEL").arg(key).ignore();
    match tokio::time::timeout(PATIENCE, both.query_async::<(Option<String>,)>(&mut connection)).await {
        Ok(Ok((value,))) => value,
        Ok(Err(error)) => {
            tracing::warn!(%error, key, "a key of the Redis of the installation could not be taken");
            None
        }
        Err(_) => None,
    }
}

/// Counts one more under a key and gives the count (`INCR`) : Redis counts, so no two who count at the same time
/// are given the same number, and none is lost between a read and a write. A count which begins ends after
/// `ttl_seconds` (for good when that is 0) : what is counted later does not give it more time. `None` when Redis
/// can not be asked, or the key holds what is no number.
pub async fn incr(app: &App, key: &str, ttl_seconds: u64) -> Option<i64> {
    let mut connection = app.events.connection().await?;
    let mut counted = redis::pipe();
    counted.atomic().cmd("INCR").arg(key).cmd("TTL").arg(key);
    let (count, left) = match tokio::time::timeout(PATIENCE, counted.query_async::<(i64, i64)>(&mut connection)).await {
        Ok(Ok(answered)) => answered,
        Ok(Err(error)) => {
            tracing::warn!(%error, key, "a count of the Redis of the installation could not be made");
            return None;
        }
        Err(_) => return None,
    };
    // A count without an end : it began just now, or the process which began it never came to say when it ends.
    if left < 0 && ttl_seconds > 0 {
        let mut ends = redis::cmd("EXPIRE");
        ends.arg(key).arg(ttl_seconds);
        if !matches!(tokio::time::timeout(PATIENCE, ends.query_async::<i64>(&mut connection)).await, Ok(Ok(_))) {
            tracing::warn!(key, "a count of the Redis of the installation was given no end : the next one gives it");
        }
    }
    Some(count)
}

/// Every key which matches a pattern, in the order Redis lists them (`KEYS`, `RedisUtils.getListOfKeys`) : for the
/// pages which show keys as the Node.js backend shows them. Empty when Redis can not be asked.
pub async fn listed(app: &App, pattern: &str) -> Vec<String> {
    let Some(mut connection) = app.events.connection().await else { return Vec::new() };
    let mut command = redis::cmd("KEYS");
    command.arg(pattern);
    match tokio::time::timeout(PATIENCE, command.query_async::<Vec<String>>(&mut connection)).await {
        Ok(Ok(keys)) => keys,
        Ok(Err(error)) => {
            tracing::warn!(%error, pattern, "the keys of the Redis of the installation could not be listed");
            Vec::new()
        }
        Err(_) => Vec::new(),
    }
}

/// The values of keys, in their order (`MGET`) : `None` for a key which is not there. Empty when Redis can not
/// be asked.
pub async fn values(app: &App, keys: &[String]) -> Vec<Option<String>> {
    if keys.is_empty() {
        return Vec::new();
    }
    let Some(mut connection) = app.events.connection().await else { return Vec::new() };
    let mut command = redis::cmd("MGET");
    command.arg(keys);
    match tokio::time::timeout(PATIENCE, command.query_async::<Vec<Option<String>>>(&mut connection)).await {
        Ok(Ok(values)) => values,
        Ok(Err(error)) => {
            tracing::warn!(%error, "keys of the Redis of the installation could not be read");
            Vec::new()
        }
        Err(_) => Vec::new(),
    }
}

/// The keys which match a pattern (`SCAN ... MATCH`), at most `most` of them. Empty when Redis can not be asked.
pub async fn keys(app: &App, pattern: &str, most: usize) -> Vec<String> {
    let Some(mut connection) = app.events.connection().await else { return Vec::new() };
    let mut found = Vec::new();
    let mut cursor = 0_u64;
    loop {
        let mut command = redis::cmd("SCAN");
        command.arg(cursor).arg("MATCH").arg(pattern).arg("COUNT").arg(1000);
        match tokio::time::timeout(PATIENCE, command.query_async::<(u64, Vec<String>)>(&mut connection)).await {
            Ok(Ok((next, keys))) => {
                found.extend(keys);
                if next == 0 || found.len() >= most {
                    found.truncate(most);
                    return found;
                }
                cursor = next;
            }
            _ => return found,
        }
    }
}

/// Items of a list, from `start` to `stop` (`LRANGE`). Empty when the list is not there or Redis can not be
/// asked.
pub async fn range(app: &App, key: &str, start: i64, stop: i64) -> Vec<String> {
    let Some(mut connection) = app.events.connection().await else { return Vec::new() };
    let mut command = redis::cmd("LRANGE");
    command.arg(key).arg(start).arg(stop);
    match tokio::time::timeout(PATIENCE, command.query_async::<Vec<String>>(&mut connection)).await {
        Ok(Ok(items)) => items,
        Ok(Err(error)) => {
            tracing::warn!(%error, key, "a list of the Redis of the installation could not be read");
            Vec::new()
        }
        Err(_) => Vec::new(),
    }
}

/// The fields of a hash with their values, in the order Redis gives them (`HGETALL`). Empty when the hash is
/// not there or Redis can not be asked.
pub async fn fields(app: &App, key: &str) -> Vec<(String, String)> {
    let Some(mut connection) = app.events.connection().await else { return Vec::new() };
    let mut command = redis::cmd("HGETALL");
    command.arg(key);
    match tokio::time::timeout(PATIENCE, command.query_async::<Vec<(String, String)>>(&mut connection)).await {
        Ok(Ok(fields)) => fields,
        Ok(Err(error)) => {
            tracing::warn!(%error, key, "a hash of the Redis of the installation could not be read");
            Vec::new()
        }
        Err(_) => Vec::new(),
    }
}

/// The value of a field of a hash (`HGET`). `None` when the hash or the field is not there, or Redis can not be
/// asked.
pub async fn field(app: &App, key: &str, field: &str) -> Option<String> {
    let mut connection = app.events.connection().await?;
    let mut command = redis::cmd("HGET");
    command.arg(key).arg(field);
    match tokio::time::timeout(PATIENCE, command.query_async::<Option<String>>(&mut connection)).await {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => {
            tracing::warn!(%error, key, "a field of a hash of the Redis of the installation could not be read");
            None
        }
        Err(_) => None,
    }
}

/// Sets a field of a hash (`HSET`), and how long the hash stays (`EXPIRE`). `false` when Redis did not take it.
pub async fn set_field(app: &App, key: &str, field: &str, value: &str, ttl_seconds: u64) -> bool {
    let Some(mut connection) = app.events.connection().await else { return false };
    let mut pipeline = redis::pipe();
    pipeline.cmd("HSET").arg(key).arg(field).arg(value).ignore().cmd("EXPIRE").arg(key).arg(ttl_seconds).ignore();
    match tokio::time::timeout(PATIENCE, pipeline.query_async::<()>(&mut connection)).await {
        Ok(Ok(())) => true,
        Ok(Err(error)) => {
            tracing::warn!(%error, key, "a field of a hash of the Redis of the installation could not be set");
            false
        }
        Err(_) => false,
    }
}

/// Removes fields of a hash (`HDEL`). Nothing happens for fields which are not there.
pub async fn remove_fields(app: &App, key: &str, fields: &[String]) {
    if fields.is_empty() {
        return;
    }
    let Some(mut connection) = app.events.connection().await else { return };
    let mut command = redis::cmd("HDEL");
    command.arg(key).arg(fields);
    if let Ok(Err(error)) = tokio::time::timeout(PATIENCE, command.query_async::<i64>(&mut connection)).await {
        tracing::warn!(%error, key, "fields of a hash of the Redis of the installation could not be removed");
    }
}

/// Adds a member to a set (`SADD`). `false` when Redis did not take it.
pub async fn add_member(app: &App, key: &str, member: &str) -> bool {
    let Some(mut connection) = app.events.connection().await else { return false };
    let mut command = redis::cmd("SADD");
    command.arg(key).arg(member);
    match tokio::time::timeout(PATIENCE, command.query_async::<i64>(&mut connection)).await {
        Ok(Ok(_)) => true,
        Ok(Err(error)) => {
            tracing::warn!(%error, key, "a member of a set of the Redis of the installation could not be added");
            false
        }
        Err(_) => false,
    }
}

/// The members of a set (`SMEMBERS`), in the order Redis gives them. Empty when the set is not there or Redis can
/// not be asked.
pub async fn members(app: &App, key: &str) -> Vec<String> {
    let Some(mut connection) = app.events.connection().await else { return Vec::new() };
    let mut command = redis::cmd("SMEMBERS");
    command.arg(key);
    match tokio::time::timeout(PATIENCE, command.query_async::<Vec<String>>(&mut connection)).await {
        Ok(Ok(members)) => members,
        Ok(Err(error)) => {
            tracing::warn!(%error, key, "a set of the Redis of the installation could not be read");
            Vec::new()
        }
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn bytes_stay_as_they_are_and_their_lengths_come_in_the_order_asked() {
        let Some((app, _root)) = crate::testing::installation("kv_bytes").await else { return };
        let name = |what: &str| format!("{TEMP_INTERNAL}:test-{what}-{}", uuid::Uuid::new_v4().simple());
        let (first, second, absent) = (name("first"), name("second"), name("absent"));
        // What no text can hold : every byte, the ones of a broken UTF-8 too.
        let bytes: Vec<u8> = (0..=255).collect();
        assert!(set_bytes(&app, &first, &bytes, 60).await);
        assert!(set_bytes(&app, &second, b"", 60).await);
        assert_eq!(get_bytes(&app, &first).await.as_deref(), Some(bytes.as_slice()));
        assert_eq!(get_bytes(&app, &second).await.as_deref(), Some(&b""[..]));
        assert_eq!(get_bytes(&app, &absent).await, None);

        let keys = [second.clone(), absent.clone(), first.clone()];
        assert_eq!(lengths(&app, &keys).await, vec![0, 0, 256]);
        assert_eq!(lengths(&app, &[]).await, Vec::<usize>::new());

        remove(&app, &[first.as_str(), second.as_str()]).await;
        assert_eq!(get_bytes(&app, &first).await, None);
    }
}
