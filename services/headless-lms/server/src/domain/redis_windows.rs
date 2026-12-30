//! Event counts over time windows, kept in Redis so every server process sees the same counts.
//!
//! Plain commands only, no scripts: an admission adds its event first and counts after, in one
//! `MULTI`, so concurrent admissions never exceed a limit. Timestamps come from the server's clock.
//! Every call fails with `Unavailable` after [`REDIS_TIMEOUT`]; callers decide what an uncountable
//! request gets.

use std::time::Duration;

use headless_lms_utils::cache::Cache;
use redis::Value;

use crate::prelude::*;

/// Short, because these calls sit in front of every stored answer.
const REDIS_TIMEOUT: Duration = Duration::from_millis(100);

/// How a window keeps its events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// Every event, scored by its time, so counts are exact. Memory grows with one key's events.
    Sliding,
    /// A counter per bucket of the given length: memory stays fixed however many events come.
    /// Counts the current bucket and enough before it to span the window, so a count may include
    /// events up to one bucket older than the window.
    Bucketed(Duration),
}

/// A window that counts events, for [`count`] and [`record`].
#[derive(Debug, Clone)]
pub struct Window {
    pub key: String,
    pub length: Duration,
    pub shape: Shape,
}

/// A sliding window refusing events past `max`, for [`admit`].
#[derive(Debug, Clone)]
pub struct Limit {
    pub key: String,
    pub length: Duration,
    pub max: u64,
}

/// Why [`admit`] refused an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refusal {
    /// How long until every full window has room again, rounded up to whole seconds.
    pub retry_after: Duration,
}

fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

/// `duration` in Redis milliseconds, at least 1: `SET … PX 0` is an error and `PEXPIRE 0` deletes.
fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis())
        .unwrap_or(i64::MAX)
        .max(1)
}

/// The buckets spanning `window` at `now_ms`, newest first, with the time each stops counting.
fn buckets(window: &Window, bucket: Duration, now_ms: i64) -> Vec<(String, i64)> {
    let bucket_ms = millis(bucket);
    let current = now_ms.div_euclid(bucket_ms);
    let span = i64::try_from(
        window
            .length
            .as_millis()
            .div_ceil(bucket.as_millis().max(1)),
    )
    .unwrap_or(i64::MAX)
    .max(1);
    (0..span)
        .map(|age| {
            let index = current - age;
            (bucket_key(window, index), (index + span) * bucket_ms)
        })
        .collect()
}

/// The key of `window`'s bucket number `index`, counted from the Unix epoch.
fn bucket_key(window: &Window, index: i64) -> String {
    format!("{}:{}", window.key, index)
}

fn bucket_keys(window: &Window, bucket: Duration, now_ms: i64) -> Vec<String> {
    buckets(window, bucket, now_ms)
        .into_iter()
        .map(|(key, _)| key)
        .collect()
}

/// A Redis reply as `T`, or [`UtilErrorType::Unavailable`] if it has another shape.
fn parse<T: redis::FromRedisValue>(value: Value) -> UtilResult<T> {
    redis::from_redis_value(value).map_err(|error| {
        UtilError::new(
            UtilErrorType::Unavailable,
            format!("Unexpected reply from Redis: {error}"),
            None,
        )
    })
}

/// What [`read`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    /// Events per window, in the order given.
    pub counts: Vec<u64>,
    /// Time left on each key given for its expiry, `None` for a key that is not set.
    pub expiries: Vec<Option<Duration>>,
    /// Whether the flag given was set; reading clears it.
    pub was_flag_set: bool,
}

#[cfg(test)]
async fn count(cache: &Cache, windows: &[Window]) -> UtilResult<Vec<u64>> {
    Ok(read(cache, windows, &[], None).await?.counts)
}

/// Counts `windows`, reads how long each key in `expiring_keys` has left, and clears the flag at
/// `flag_key`, all in one round trip.
pub async fn read(
    cache: &Cache,
    windows: &[Window],
    expiring_keys: &[String],
    flag_key: Option<&str>,
) -> UtilResult<Reading> {
    if windows.is_empty() && expiring_keys.is_empty() && flag_key.is_none() {
        return Ok(Reading {
            counts: Vec::new(),
            expiries: Vec::new(),
            was_flag_set: false,
        });
    }
    let now = now_ms();
    let mut pipeline = redis::pipe();
    for window in windows {
        match window.shape {
            Shape::Sliding => {
                pipeline
                    .cmd("ZCOUNT")
                    .arg(&window.key)
                    .arg(format!("({}", now - millis(window.length)))
                    .arg("+inf");
            }
            Shape::Bucketed(bucket) => {
                pipeline.cmd("MGET").arg(bucket_keys(window, bucket, now));
            }
        }
    }
    for key in expiring_keys {
        pipeline.cmd("PTTL").arg(key);
    }
    if let Some(flag_key) = flag_key {
        pipeline.cmd("GETDEL").arg(flag_key);
    }
    let replies: Vec<Value> = cache.run_pipeline(&pipeline, REDIS_TIMEOUT).await?;
    if replies.len() != windows.len() + expiring_keys.len() + usize::from(flag_key.is_some()) {
        return Err(UtilError::new(
            UtilErrorType::Unavailable,
            "Unexpected reply length from Redis to a count".to_string(),
            None,
        ));
    }
    let mut replies = replies.into_iter();
    let counts = windows
        .iter()
        .zip(replies.by_ref())
        .map(|(window, reply)| match window.shape {
            Shape::Sliding => parse::<u64>(reply),
            Shape::Bucketed(_) => Ok(parse::<Vec<Option<u64>>>(reply)?
                .into_iter()
                .flatten()
                .sum()),
        })
        .collect::<UtilResult<_>>()?;
    let expiries = replies
        .by_ref()
        .take(expiring_keys.len())
        .map(|reply| {
            // Negative for a missing key or one without an expiry.
            let left_ms = parse::<i64>(reply)?;
            Ok(u64::try_from(left_ms).ok().map(Duration::from_millis))
        })
        .collect::<UtilResult<_>>()?;
    let was_flag_set = match replies.next() {
        Some(reply) => parse::<Option<String>>(reply)?.is_some(),
        None => false,
    };
    Ok(Reading {
        counts,
        expiries,
        was_flag_set,
    })
}

/// How long until `window` holds fewer than `limit` events, zero if it already does.
pub async fn time_until_below(cache: &Cache, window: &Window, limit: u64) -> UtilResult<Duration> {
    let now = now_ms();
    let limit_ms = millis(window.length);
    let freed_at = match window.shape {
        Shape::Sliding => {
            // The window drops below the limit when its limit-th newest event expires.
            let offset = limit.saturating_sub(1);
            let mut pipeline = redis::pipe();
            pipeline
                .cmd("ZREVRANGEBYSCORE")
                .arg(&window.key)
                .arg("+inf")
                .arg(format!("({}", now - limit_ms))
                .arg("WITHSCORES")
                .arg("LIMIT")
                .arg(offset)
                .arg(1);
            let mut replies: Vec<Value> = cache.run_pipeline(&pipeline, REDIS_TIMEOUT).await?;
            parse::<Vec<(String, f64)>>(replies.pop().unwrap_or(Value::Nil))?
                .first()
                .map(|(_, score)| *score as i64 + limit_ms)
        }
        Shape::Bucketed(bucket) => {
            let buckets = buckets(window, bucket, now);
            let mut pipeline = redis::pipe();
            pipeline
                .cmd("MGET")
                .arg(buckets.iter().map(|(key, _)| key).collect::<Vec<_>>());
            let mut replies: Vec<Value> = cache.run_pipeline(&pipeline, REDIS_TIMEOUT).await?;
            let counts = parse::<Vec<Option<u64>>>(replies.pop().unwrap_or(Value::Nil))?;
            let mut newer = 0;
            buckets
                .iter()
                .zip(counts)
                .find_map(|((_, stops_counting_at), count)| {
                    newer += count.unwrap_or(0);
                    (newer >= limit).then_some(*stops_counting_at)
                })
        }
    };
    let wait_ms = freed_at.map_or(0, |freed_at| freed_at - now);
    Ok(Duration::from_millis(u64::try_from(wait_ms).unwrap_or(0)))
}

/// Counts the event `member` in every window, and in the same round trip removes it from the
/// windows at `removed_keys`, like [`remove`], and sets each flag in `flags` for its lifetime.
/// `member` must be unique per event; recording the same one again counts it once in a sliding
/// window.
pub async fn record(
    cache: &Cache,
    windows: &[Window],
    member: &str,
    removed_keys: &[String],
    flags: &[(String, Duration)],
) -> UtilResult<()> {
    if windows.is_empty() && removed_keys.is_empty() && flags.is_empty() {
        return Ok(());
    }
    let now = now_ms();
    let mut pipeline = redis::pipe();
    push_remove(&mut pipeline, removed_keys, member);
    for (key, lifetime) in flags {
        push_set_flag(&mut pipeline, key, *lifetime);
    }
    for window in windows {
        let length = millis(window.length);
        match window.shape {
            Shape::Sliding => {
                pipeline
                    .cmd("ZREMRANGEBYSCORE")
                    .arg(&window.key)
                    .arg("-inf")
                    .arg(now - length)
                    .ignore()
                    .cmd("ZADD")
                    .arg(&window.key)
                    .arg(now)
                    .arg(member)
                    .ignore()
                    .cmd("PEXPIRE")
                    .arg(&window.key)
                    .arg(length)
                    .ignore();
            }
            Shape::Bucketed(bucket) => {
                let key = bucket_key(window, now.div_euclid(millis(bucket)));
                pipeline
                    .cmd("INCR")
                    .arg(&key)
                    .ignore()
                    .cmd("PEXPIRE")
                    .arg(&key)
                    .arg(length + millis(bucket))
                    .ignore();
            }
        }
    }
    cache.run_pipeline::<()>(&pipeline, REDIS_TIMEOUT).await
}

/// Records the event `member` in every limit's window if each has room, otherwise records nothing.
/// `member` must be unique per event.
pub async fn admit(
    cache: &Cache,
    limits: &[Limit],
    member: &str,
) -> UtilResult<Result<(), Refusal>> {
    if limits.is_empty() {
        return Ok(Ok(()));
    }
    let now = now_ms();
    let mut transaction = redis::pipe();
    transaction.atomic();
    for limit in limits {
        let length = millis(limit.length);
        // The entry at this rank from the newest is the one whose expiry makes room for this event.
        let freeing_rank = -i64::try_from(limit.max).unwrap_or(i64::MAX - 1) - 1;
        transaction
            .cmd("ZREMRANGEBYSCORE")
            .arg(&limit.key)
            .arg("-inf")
            .arg(now - length)
            .ignore()
            .cmd("ZADD")
            .arg(&limit.key)
            .arg(now)
            .arg(member)
            .ignore()
            .cmd("ZCARD")
            .arg(&limit.key)
            .cmd("ZRANGE")
            .arg(&limit.key)
            .arg(freeing_rank)
            .arg(freeing_rank)
            .arg("WITHSCORES")
            .cmd("PEXPIRE")
            .arg(&limit.key)
            .arg(length)
            .ignore();
    }
    let replies: Vec<Value> = cache.run_pipeline(&transaction, REDIS_TIMEOUT).await?;
    if replies.len() != limits.len() * 2 {
        return Err(UtilError::new(
            UtilErrorType::Unavailable,
            "Unexpected reply from Redis to an admission".to_string(),
            None,
        ));
    }
    let mut replies = replies.into_iter();
    let mut wait_ms: Option<i64> = None;
    for limit in limits {
        let (Some(held), Some(freeing)) = (replies.next(), replies.next()) else {
            return Err(UtilError::new(
                UtilErrorType::Unavailable,
                "Unexpected reply from Redis to an admission".to_string(),
                None,
            ));
        };
        if parse::<u64>(held)? > limit.max {
            let freed_at = parse::<Vec<(String, f64)>>(freeing)?
                .first()
                .map_or(now, |(_, score)| *score as i64)
                + millis(limit.length);
            wait_ms = Some(wait_ms.unwrap_or(0).max(freed_at - now));
        }
    }
    let Some(wait_ms) = wait_ms else {
        return Ok(Ok(()));
    };
    let keys: Vec<String> = limits.iter().map(|limit| limit.key.clone()).collect();
    if let Err(error) = remove(cache, &keys, member).await {
        warn!("Cannot take a refused event back out of its windows: {error}");
    }
    let wait_ms = u64::try_from(wait_ms).unwrap_or(0);
    Ok(Err(Refusal {
        retry_after: Duration::from_millis(wait_ms),
    }))
}

/// Takes the event `member` back out of the sliding windows at `keys`.
pub async fn remove(cache: &Cache, keys: &[String], member: &str) -> UtilResult<()> {
    if keys.is_empty() {
        return Ok(());
    }
    let mut pipeline = redis::pipe();
    push_remove(&mut pipeline, keys, member);
    cache.run_pipeline::<()>(&pipeline, REDIS_TIMEOUT).await
}

#[cfg(test)]
async fn set_flag(cache: &Cache, key: &str, lifetime: Duration) -> UtilResult<()> {
    let mut pipeline = redis::pipe();
    push_set_flag(&mut pipeline, key, lifetime);
    cache.run_pipeline::<()>(&pipeline, REDIS_TIMEOUT).await
}

fn push_remove(pipeline: &mut redis::Pipeline, keys: &[String], member: &str) {
    for key in keys {
        pipeline.cmd("ZREM").arg(key).arg(member).ignore();
    }
}

fn push_set_flag(pipeline: &mut redis::Pipeline, key: &str, lifetime: Duration) {
    pipeline
        .cmd("SET")
        .arg(key)
        .arg(1)
        .arg("PX")
        .arg(millis(lifetime))
        .ignore();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helper::test_redis_url;

    /// `None` only without `REDIS_URL`; a configured Redis that cannot be reached fails the test.
    async fn connected_cache() -> Option<Cache> {
        let url = test_redis_url()?;
        let cache = Cache::new(&url).expect("REDIS_URL is set but not a usable Redis URL");
        for _ in 0..50 {
            if cache.initial_connection_successful() {
                return Some(cache);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("REDIS_URL is set but Redis cannot be reached");
    }

    fn sliding(key: &str) -> Window {
        Window {
            key: key.to_string(),
            length: Duration::from_secs(60),
            shape: Shape::Sliding,
        }
    }

    #[tokio::test]
    async fn an_unreachable_redis_is_reported_rather_than_counted_as_zero() {
        let cache = Cache::new("redis://127.0.0.1:1").expect("cache");
        assert!(count(&cache, &[sliding("key")]).await.is_err());
        let limit = Limit {
            key: "key".to_string(),
            length: Duration::from_secs(60),
            max: 1,
        };
        assert!(admit(&cache, &[limit], "member").await.is_err());
    }

    /// Needs `REDIS_URL`; passes vacuously without it.
    #[tokio::test]
    async fn a_limit_admits_up_to_its_max_and_then_says_when_it_frees() {
        let Some(cache) = connected_cache().await else {
            return;
        };
        let key = format!("redis-windows-test:{}", Uuid::new_v4());
        let limit = Limit {
            key: key.clone(),
            length: Duration::from_secs(60),
            max: 2,
        };
        for member in ["a", "b"] {
            assert_eq!(
                admit(&cache, std::slice::from_ref(&limit), member)
                    .await
                    .unwrap(),
                Ok(())
            );
        }
        let refusal = admit(&cache, std::slice::from_ref(&limit), "c")
            .await
            .unwrap()
            .expect_err("the window is full");
        assert!(refusal.retry_after > Duration::from_secs(55));
        assert!(refusal.retry_after <= Duration::from_secs(60));
        assert_eq!(count(&cache, &[sliding(&key)]).await.unwrap(), vec![2]);
        remove(&cache, std::slice::from_ref(&key), "a")
            .await
            .unwrap();
        assert_eq!(count(&cache, &[sliding(&key)]).await.unwrap(), vec![1]);
        let flag = format!("{key}:flag");
        let take_flag = || async {
            let reading = read(&cache, &[sliding(&key)], &[], Some(&flag))
                .await
                .unwrap();
            (reading.counts, reading.was_flag_set)
        };
        assert_eq!(take_flag().await, (vec![1], false));
        set_flag(&cache, &flag, Duration::from_secs(60))
            .await
            .unwrap();
        assert_eq!(take_flag().await, (vec![1], true));
        assert_eq!(take_flag().await, (vec![1], false));
        cache.invalidate(&key).await;
    }

    /// Needs `REDIS_URL`; passes vacuously without it.
    #[tokio::test]
    async fn a_refusal_waits_for_the_last_full_window_to_free() {
        let Some(cache) = connected_cache().await else {
            return;
        };
        let prefix = format!("redis-windows-test:{}", Uuid::new_v4());
        let limits = [
            Limit {
                key: format!("{prefix}:short"),
                length: Duration::from_secs(2),
                max: 1,
            },
            Limit {
                key: format!("{prefix}:long"),
                length: Duration::from_secs(600),
                max: 1,
            },
        ];
        assert_eq!(admit(&cache, &limits, "a").await.unwrap(), Ok(()));
        let refusal = admit(&cache, &limits, "b")
            .await
            .unwrap()
            .expect_err("both windows are full");
        assert!(refusal.retry_after > Duration::from_secs(500));
        for limit in &limits {
            cache.invalidate(&limit.key).await;
        }
    }

    /// Needs `REDIS_URL`; passes vacuously without it.
    #[tokio::test]
    async fn concurrent_admissions_never_exceed_the_max() {
        let Some(cache) = connected_cache().await else {
            return;
        };
        let limit = Limit {
            key: format!("redis-windows-test:{}", Uuid::new_v4()),
            length: Duration::from_secs(60),
            max: 5,
        };
        let admissions = futures_util::future::join_all((0..40).map(|i| {
            let cache = cache.clone();
            let limit = limit.clone();
            async move {
                admit(&cache, std::slice::from_ref(&limit), &i.to_string())
                    .await
                    .unwrap()
            }
        }))
        .await;
        let admitted = admissions
            .iter()
            .filter(|admission| admission.is_ok())
            .count();
        assert!((1..=5).contains(&admitted), "admitted {admitted}");
        assert_eq!(
            count(&cache, &[sliding(&limit.key)]).await.unwrap(),
            vec![u64::try_from(admitted).unwrap()]
        );
        cache.invalidate(&limit.key).await;
    }

    /// Needs `REDIS_URL`; passes vacuously without it.
    #[tokio::test]
    async fn a_bucketed_window_counts_every_recorded_event() {
        let Some(cache) = connected_cache().await else {
            return;
        };
        let window = Window {
            key: format!("redis-windows-test:{}", Uuid::new_v4()),
            length: Duration::from_secs(60),
            shape: Shape::Bucketed(Duration::from_secs(10)),
        };
        for _ in 0..3 {
            record(&cache, std::slice::from_ref(&window), "same", &[], &[])
                .await
                .unwrap();
        }
        assert_eq!(
            count(&cache, std::slice::from_ref(&window)).await.unwrap(),
            vec![3]
        );
        let wait = time_until_below(&cache, &window, 3).await.unwrap();
        assert!(wait > Duration::from_secs(50) && wait <= Duration::from_secs(70));
        assert_eq!(
            time_until_below(&cache, &window, 4).await.unwrap(),
            Duration::ZERO
        );
        cache
            .invalidate_matching(&format!("{}:*", window.key))
            .await;
    }

    /// Needs `REDIS_URL`; passes vacuously without it.
    #[tokio::test]
    async fn a_full_sliding_window_frees_when_its_limit_th_newest_event_expires() {
        let Some(cache) = connected_cache().await else {
            return;
        };
        let window = sliding(&format!("redis-windows-test:{}", Uuid::new_v4()));
        for member in ["a", "b"] {
            record(&cache, std::slice::from_ref(&window), member, &[], &[])
                .await
                .unwrap();
        }
        let wait = time_until_below(&cache, &window, 2).await.unwrap();
        assert!(wait > Duration::from_secs(55) && wait <= Duration::from_secs(60));
        assert_eq!(
            time_until_below(&cache, &window, 3).await.unwrap(),
            Duration::ZERO
        );
        cache.invalidate(&window.key).await;
    }

    /// Needs `REDIS_URL`; passes vacuously without it.
    #[tokio::test]
    async fn a_flag_set_while_recording_reads_back_with_its_expiry() {
        let Some(cache) = connected_cache().await else {
            return;
        };
        let window = sliding(&format!("redis-windows-test:{}", Uuid::new_v4()));
        let flag = format!("{}:flag", window.key);
        let missing = format!("{}:missing", window.key);
        record(
            &cache,
            std::slice::from_ref(&window),
            "a",
            &[],
            &[(flag.clone(), Duration::from_secs(300))],
        )
        .await
        .unwrap();
        let reading = read(
            &cache,
            std::slice::from_ref(&window),
            &[flag.clone(), missing],
            None,
        )
        .await
        .unwrap();
        assert_eq!(reading.counts, vec![1]);
        assert!(reading.expiries[0].is_some_and(|left| left > Duration::from_secs(290)));
        assert_eq!(reading.expiries[1], None);
        cache.invalidate(&window.key).await;
        cache.invalidate(&flag).await;
    }
}
