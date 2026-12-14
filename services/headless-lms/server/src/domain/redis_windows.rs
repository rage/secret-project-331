//! Sliding-window event counts kept in Redis, so every server process sees the same counts.
//!
//! Each window is a sorted set of events scored by Redis's own clock, trimmed and given a TTL by the
//! same script that reads or writes it, so no key outlives its window. Every call fails with
//! `Unavailable` after [`REDIS_TIMEOUT`]; callers decide what an uncountable request gets.

use std::sync::LazyLock;
use std::time::Duration;

use headless_lms_utils::cache::Cache;
use redis::Script;

use crate::prelude::*;

/// Short, because these calls sit in front of every stored answer.
const REDIS_TIMEOUT: Duration = Duration::from_millis(100);

/// One sliding window of `length`, refusing events past `limit`.
#[derive(Debug, Clone)]
pub struct Window {
    pub key: String,
    pub length: Duration,
    /// `None` only counts.
    pub limit: Option<u64>,
}

/// Why [`admit`] refused an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refusal {
    /// How long until every full window has room again, rounded up to whole seconds.
    pub retry_after: Duration,
}

static COUNT_SCRIPT: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
local time = redis.call('TIME')
local now = tonumber(time[1]) * 1000 + math.floor(tonumber(time[2]) / 1000)
local counts = {}
for i, key in ipairs(KEYS) do
  redis.call('ZREMRANGEBYSCORE', key, '-inf', now - tonumber(ARGV[i]))
  counts[i] = redis.call('ZCARD', key)
end
return counts
",
    )
});

static ADMIT_SCRIPT: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
local time = redis.call('TIME')
local now = tonumber(time[1]) * 1000 + math.floor(tonumber(time[2]) / 1000)
local member = ARGV[1]
local full = 0
local wait = 0
for i, key in ipairs(KEYS) do
  local length = tonumber(ARGV[2 * i])
  local limit = tonumber(ARGV[2 * i + 1])
  redis.call('ZREMRANGEBYSCORE', key, '-inf', now - length)
  if limit > 0 then
    local count = redis.call('ZCARD', key)
    if count >= limit then
      local freeing = redis.call('ZRANGE', key, count - limit, count - limit, 'WITHSCORES')
      full = i
      wait = math.max(wait, tonumber(freeing[2]) + length - now)
    end
  end
end
if full > 0 then
  return {full, wait}
end
for i, key in ipairs(KEYS) do
  redis.call('ZADD', key, now, member)
  redis.call('PEXPIRE', key, tonumber(ARGV[2 * i]))
end
return {0, 0}
",
    )
});

static REMOVE_SCRIPT: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
for _, key in ipairs(KEYS) do
  redis.call('ZREM', key, ARGV[1])
end
return 0
",
    )
});

static SET_FLAG_SCRIPT: LazyLock<Script> =
    LazyLock::new(|| Script::new("return redis.call('SET', KEYS[1], '1', 'PX', ARGV[1])"));

static TAKE_FLAG_SCRIPT: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
local value = redis.call('GET', KEYS[1])
if value then
  redis.call('DEL', KEYS[1])
  return 1
end
return 0
",
    )
});

fn millis(duration: Duration) -> String {
    duration.as_millis().max(1).to_string()
}

/// How many events each of `windows` holds now, whatever its limit.
pub async fn count(cache: &Cache, windows: &[Window]) -> UtilResult<Vec<u64>> {
    if windows.is_empty() {
        return Ok(Vec::new());
    }
    let keys: Vec<String> = windows.iter().map(|window| window.key.clone()).collect();
    let args: Vec<String> = windows.iter().map(|window| millis(window.length)).collect();
    cache
        .run_script(&COUNT_SCRIPT, &keys, &args, REDIS_TIMEOUT)
        .await
}

/// Records the event `member` in every window if each has room under its limit, otherwise records
/// nothing. `member` must be unique per event.
pub async fn admit(
    cache: &Cache,
    windows: &[Window],
    member: &str,
) -> UtilResult<Result<(), Refusal>> {
    if windows.is_empty() {
        return Ok(Ok(()));
    }
    let keys: Vec<String> = windows.iter().map(|window| window.key.clone()).collect();
    let mut args = vec![member.to_string()];
    for window in windows {
        args.push(millis(window.length));
        args.push(window.limit.unwrap_or(0).to_string());
    }
    let (index, retry_after_ms): (i64, i64) = cache
        .run_script(&ADMIT_SCRIPT, &keys, &args, REDIS_TIMEOUT)
        .await?;
    if index <= 0 {
        return Ok(Ok(()));
    }
    let retry_after_ms = u64::try_from(retry_after_ms).unwrap_or(0);
    Ok(Err(Refusal {
        retry_after: Duration::from_secs(retry_after_ms.div_ceil(1000).max(1)),
    }))
}

/// Takes the event `member` back out of the windows at `keys`.
pub async fn remove(cache: &Cache, keys: &[String], member: &str) -> UtilResult<()> {
    if keys.is_empty() {
        return Ok(());
    }
    cache
        .run_script::<i64>(&REMOVE_SCRIPT, keys, &[member.to_string()], REDIS_TIMEOUT)
        .await?;
    Ok(())
}

/// Sets a flag at `key` that expires after `lifetime`.
pub async fn set_flag(cache: &Cache, key: &str, lifetime: Duration) -> UtilResult<()> {
    cache
        .run_script::<redis::Value>(
            &SET_FLAG_SCRIPT,
            &[key.to_string()],
            &[millis(lifetime)],
            REDIS_TIMEOUT,
        )
        .await?;
    Ok(())
}

/// Clears the flag at `key`, returning whether it was set.
pub async fn take_flag(cache: &Cache, key: &str) -> UtilResult<bool> {
    let taken: i64 = cache
        .run_script(&TAKE_FLAG_SCRIPT, &[key.to_string()], &[], REDIS_TIMEOUT)
        .await?;
    Ok(taken == 1)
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

    #[tokio::test]
    async fn an_unreachable_redis_is_reported_rather_than_counted_as_zero() {
        let cache = Cache::new("redis://127.0.0.1:1").expect("cache");
        let window = Window {
            key: "key".to_string(),
            length: Duration::from_secs(60),
            limit: Some(1),
        };
        let result = count(&cache, std::slice::from_ref(&window)).await;
        assert!(result.is_err());
        let result = admit(&cache, std::slice::from_ref(&window), "member").await;
        assert!(result.is_err());
    }

    /// Needs `REDIS_URL`; passes vacuously without it.
    #[tokio::test]
    async fn a_window_admits_up_to_its_limit_and_then_says_when_it_frees() {
        let Some(cache) = connected_cache().await else {
            return;
        };
        let key = format!("redis-windows-test:{}", Uuid::new_v4());
        let window = Window {
            key: key.clone(),
            length: Duration::from_secs(60),
            limit: Some(2),
        };
        for member in ["a", "b"] {
            assert_eq!(
                admit(&cache, std::slice::from_ref(&window), member)
                    .await
                    .unwrap(),
                Ok(())
            );
        }
        let refusal = admit(&cache, std::slice::from_ref(&window), "c")
            .await
            .unwrap()
            .expect_err("the window is full");
        assert!(refusal.retry_after <= Duration::from_secs(60));
        assert_eq!(
            count(&cache, std::slice::from_ref(&window)).await.unwrap(),
            vec![2]
        );
        remove(&cache, std::slice::from_ref(&key), "a")
            .await
            .unwrap();
        assert_eq!(
            count(&cache, std::slice::from_ref(&window)).await.unwrap(),
            vec![1]
        );
        assert!(!take_flag(&cache, &format!("{key}:flag")).await.unwrap());
        set_flag(&cache, &format!("{key}:flag"), Duration::from_secs(60))
            .await
            .unwrap();
        assert!(take_flag(&cache, &format!("{key}:flag")).await.unwrap());
        assert!(!take_flag(&cache, &format!("{key}:flag")).await.unwrap());
        cache.invalidate(&key).await;
    }

    /// Needs `REDIS_URL`; passes vacuously without it.
    #[tokio::test]
    async fn a_refusal_waits_for_the_last_full_window_to_free() {
        let Some(cache) = connected_cache().await else {
            return;
        };
        let prefix = format!("redis-windows-test:{}", Uuid::new_v4());
        let windows = [
            Window {
                key: format!("{prefix}:short"),
                length: Duration::from_secs(2),
                limit: Some(1),
            },
            Window {
                key: format!("{prefix}:long"),
                length: Duration::from_secs(600),
                limit: Some(1),
            },
        ];
        assert_eq!(admit(&cache, &windows, "a").await.unwrap(), Ok(()));
        let refusal = admit(&cache, &windows, "b")
            .await
            .unwrap()
            .expect_err("both windows are full");
        assert!(refusal.retry_after > Duration::from_secs(500));
        for window in &windows {
            cache.invalidate(&window.key).await;
        }
    }
}
