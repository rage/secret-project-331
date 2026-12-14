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
/// The granularity of a [`Shape::Bucketed`] window.
const BUCKET: Duration = Duration::from_secs(10);

/// How a window keeps its events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// Every event, scored by its time, so counts are exact. Memory grows with one key's events.
    Sliding,
    /// A counter per [`BUCKET`], for windows every user adds to: memory stays fixed however fast
    /// events come. Counts the current bucket and enough before it to span the window.
    Bucketed,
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

fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis())
        .unwrap_or(i64::MAX)
        .max(1)
}

/// The keys of the buckets spanning `window` at `now_ms`, newest first.
fn bucket_keys(window: &Window, now_ms: i64) -> Vec<String> {
    let bucket_ms = millis(BUCKET);
    let current = now_ms.div_euclid(bucket_ms);
    let span = i64::try_from(window.length.as_millis().div_ceil(BUCKET.as_millis()))
        .unwrap_or(i64::MAX)
        .max(1);
    (0..span)
        .map(|age| format!("{}:{}", window.key, current - age))
        .collect()
}

fn parse<T: redis::FromRedisValue>(value: Value) -> UtilResult<T> {
    redis::from_redis_value(value).map_err(|error| {
        UtilError::new(
            UtilErrorType::Unavailable,
            format!("Unexpected reply from Redis: {error}"),
            None,
        )
    })
}

/// How many events each of `windows` holds now.
pub async fn count(cache: &Cache, windows: &[Window]) -> UtilResult<Vec<u64>> {
    Ok(count_and_take_flag(cache, windows, None).await?.0)
}

/// [`count`], and in the same round trip clears the flag at `flag_key`, if given, returning whether
/// it was set.
pub async fn count_and_take_flag(
    cache: &Cache,
    windows: &[Window],
    flag_key: Option<&str>,
) -> UtilResult<(Vec<u64>, bool)> {
    if windows.is_empty() && flag_key.is_none() {
        return Ok((Vec::new(), false));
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
            Shape::Bucketed => {
                pipeline.cmd("MGET").arg(bucket_keys(window, now));
            }
        }
    }
    if let Some(flag_key) = flag_key {
        pipeline.cmd("GETDEL").arg(flag_key);
    }
    let mut replies: Vec<Value> = cache.run_pipeline(&pipeline, REDIS_TIMEOUT).await?;
    let was_flag_set = match flag_key {
        Some(_) => parse::<Option<String>>(replies.pop().unwrap_or(Value::Nil))?.is_some(),
        None => false,
    };
    let counts = windows
        .iter()
        .zip(replies)
        .map(|(window, reply)| match window.shape {
            Shape::Sliding => parse::<u64>(reply),
            Shape::Bucketed => Ok(parse::<Vec<Option<u64>>>(reply)?
                .into_iter()
                .flatten()
                .sum()),
        })
        .collect::<UtilResult<_>>()?;
    Ok((counts, was_flag_set))
}

/// Counts the event `member` in every window, and in the same round trip removes it from the
/// windows at `removed_keys`, like [`remove`]. `member` must be unique per event; recording the same
/// one again counts it once in a sliding window.
pub async fn record(
    cache: &Cache,
    windows: &[Window],
    member: &str,
    removed_keys: &[String],
) -> UtilResult<()> {
    if windows.is_empty() && removed_keys.is_empty() {
        return Ok(());
    }
    let now = now_ms();
    let mut pipeline = redis::pipe();
    for key in removed_keys {
        pipeline.cmd("ZREM").arg(key).arg(member).ignore();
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
            Shape::Bucketed => {
                let bucket = bucket_keys(window, now).swap_remove(0);
                pipeline
                    .cmd("INCR")
                    .arg(&bucket)
                    .ignore()
                    .cmd("PEXPIRE")
                    .arg(&bucket)
                    .arg(length + millis(BUCKET))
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
            unreachable!("the reply length was checked");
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
        retry_after: Duration::from_secs(wait_ms.div_ceil(1000).max(1)),
    }))
}

/// Takes the event `member` back out of the sliding windows at `keys`.
pub async fn remove(cache: &Cache, keys: &[String], member: &str) -> UtilResult<()> {
    if keys.is_empty() {
        return Ok(());
    }
    let mut pipeline = redis::pipe();
    for key in keys {
        pipeline.cmd("ZREM").arg(key).arg(member).ignore();
    }
    cache.run_pipeline::<()>(&pipeline, REDIS_TIMEOUT).await
}

/// Sets a flag at `key` that expires after `lifetime`.
pub async fn set_flag(cache: &Cache, key: &str, lifetime: Duration) -> UtilResult<()> {
    let mut pipeline = redis::pipe();
    pipeline
        .cmd("SET")
        .arg(key)
        .arg(1)
        .arg("PX")
        .arg(millis(lifetime))
        .ignore();
    cache.run_pipeline::<()>(&pipeline, REDIS_TIMEOUT).await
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
            count_and_take_flag(&cache, &[sliding(&key)], Some(&flag))
                .await
                .unwrap()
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
            shape: Shape::Bucketed,
        };
        for _ in 0..3 {
            record(&cache, std::slice::from_ref(&window), "same", &[])
                .await
                .unwrap();
        }
        assert_eq!(
            count(&cache, std::slice::from_ref(&window)).await.unwrap(),
            vec![3]
        );
        cache
            .invalidate_matching(&format!("{}:*", window.key))
            .await;
    }
}
