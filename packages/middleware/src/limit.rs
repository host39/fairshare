//! Limits on how often and how many at once. They live in memory, so each server process counts for
//! itself.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;
use fairshare_core::DomainError;
use tokio::sync::Semaphore;

use crate::auth::Caller;
use crate::error_handler::HttpError;

/// How many keys a limiter remembers. Past it, keys nobody used lately go first.
const MAX_KEYS: usize = 100_000;

#[derive(Clone, Copy, Debug)]
struct Bucket {
    start: Instant,
    previous: u32,
    current: u32,
}

#[derive(Debug)]
struct Buckets<K> {
    kept: HashMap<K, Bucket>,
    swept: Instant,
}

/// Allows a number of requests per key in a sliding window. The previous window counts by how much
/// of it still overlaps, so a burst across a boundary cannot double the limit.
#[derive(Debug)]
pub struct Limiter<K> {
    limit: u32,
    window: Duration,
    buckets: Mutex<Buckets<K>>,
}

impl<K: Copy + Eq + Hash> Limiter<K> {
    pub fn new(limit: u32, window: Duration) -> Arc<Self> {
        Arc::new(Self {
            limit,
            window,
            buckets: Mutex::new(Buckets {
                kept: HashMap::new(),
                swept: Instant::now(),
            }),
        })
    }

    /// Counts a request, or refuses it. Refused requests do not count.
    pub fn check(&self, key: K) -> Result<(), HttpError> {
        if self.admits(key, Instant::now()) {
            return Ok(());
        }
        Err(DomainError::rate_limited("Too many requests. Slow down and try again shortly.").into())
    }

    fn admits(&self, key: K, now: Instant) -> bool {
        let mut buckets = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);
        self.sweep(&mut buckets, now);
        let bucket = buckets.kept.entry(key).or_insert(Bucket {
            start: now,
            previous: 0,
            current: 0,
        });
        let mut elapsed = now.saturating_duration_since(bucket.start);
        if elapsed >= self.window * 2 {
            *bucket = Bucket {
                start: now,
                previous: 0,
                current: 0,
            };
            elapsed = Duration::ZERO;
        } else if elapsed >= self.window {
            bucket.start += self.window;
            bucket.previous = std::mem::take(&mut bucket.current);
            elapsed -= self.window;
        }
        let window = self.window.as_millis().max(1);
        let overlap = window.saturating_sub(elapsed.as_millis());
        let used = u128::from(bucket.previous) * overlap / window + u128::from(bucket.current);
        if used >= u128::from(self.limit) {
            return false;
        }
        bucket.current += 1;
        true
    }

    /// Forgets keys that no longer count: once a window, and whenever the map is full. Still full,
    /// it forgets the older half, which only gives those keys a fresh budget.
    fn sweep(&self, buckets: &mut Buckets<K>, now: Instant) {
        let full = buckets.kept.len() >= MAX_KEYS;
        if !full && now.saturating_duration_since(buckets.swept) < self.window {
            return;
        }
        buckets.swept = now;
        buckets
            .kept
            .retain(|_, bucket| now.saturating_duration_since(bucket.start) < self.window * 2);
        if buckets.kept.len() >= MAX_KEYS {
            let mut starts: Vec<Instant> =
                buckets.kept.values().map(|bucket| bucket.start).collect();
            let middle = starts.len() / 2;
            let (_, median, _) = starts.select_nth_unstable(middle);
            let median = *median;
            buckets.kept.retain(|_, bucket| bucket.start > median);
        }
    }
}

/// Counts requests per signed-in person. Goes inside [`crate::authenticate`].
pub async fn limit(
    State(limiter): State<Arc<Limiter<uuid::Uuid>>>,
    caller: Caller,
    request: Request,
    next: Next,
) -> Result<Response, HttpError> {
    limiter.check(caller.person)?;
    Ok(next.run(request).await)
}

/// How many requests may run at once.
pub type Slots = Arc<Semaphore>;

/// Runs the request in a free slot, or refuses it, so slow upstream calls cannot pile up.
pub async fn bound(
    State(slots): State<Slots>,
    request: Request,
    next: Next,
) -> Result<Response, HttpError> {
    let Ok(_slot) = slots.try_acquire() else {
        return Err(DomainError::rate_limited("The server is busy. Try again in a moment.").into());
    };
    Ok(next.run(request).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    #[test]
    fn slides_from_one_window_to_the_next() {
        let limiter = Limiter::new(4, MINUTE);
        let start = Instant::now();
        let used = |at: Duration| (0..10).filter(|_| limiter.admits(1, start + at)).count();
        assert_eq!(used(Duration::ZERO), 4);
        assert_eq!(used(MINUTE / 2), 0);
        // Half of the first window still overlaps, so two of its four count.
        assert_eq!(used(MINUTE * 3 / 2), 2);
        assert_eq!(used(MINUTE * 5), 4);
    }

    #[test]
    fn counts_each_key_on_its_own() {
        let limiter = Limiter::new(1, MINUTE);
        let now = Instant::now();
        assert!(limiter.admits(1, now));
        assert!(!limiter.admits(1, now));
        assert!(limiter.admits(2, now));
    }

    #[test]
    fn forgets_keys_when_full_and_when_idle() {
        let limiter = Limiter::new(1, MINUTE);
        let start = Instant::now();
        for key in 0..MAX_KEYS + 10 {
            limiter.admits(key, start + Duration::from_nanos(key as u64));
        }
        let kept = || limiter.buckets.lock().expect("buckets").kept.len();
        assert!(kept() < MAX_KEYS);
        limiter.admits(0, start + MINUTE * 3);
        assert_eq!(kept(), 1);
    }
}
