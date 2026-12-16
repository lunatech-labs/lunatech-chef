//! One clock for the fake Keycloak, the service under test and the caller's hooks: the capture
//! ran on two days (steps 1-129 on 2026-12-14, 130-202 on 2026-12-15), so a token minted on the
//! first day is expired on the second unless the clock the tokens follow moves with the service's.

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use chrono::{DateTime, Utc};

/// An instant in Unix seconds, shared by every clone.
#[derive(Debug, Clone)]
pub struct SharedClock(Arc<AtomicI64>);

impl SharedClock {
    pub fn new(unix_seconds: i64) -> SharedClock {
        SharedClock(Arc::new(AtomicI64::new(unix_seconds)))
    }

    pub fn at(instant: DateTime<Utc>) -> SharedClock {
        SharedClock::new(instant.timestamp())
    }

    pub fn now(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }

    pub fn set(&self, unix_seconds: i64) {
        self.0.store(unix_seconds, Ordering::SeqCst);
    }

    pub fn set_instant(&self, instant: DateTime<Utc>) {
        self.set(instant.timestamp());
    }

    pub fn advance(&self, seconds: i64) {
        self.0.fetch_add(seconds, Ordering::SeqCst);
    }

    /// The instant as a date and time; `None` outside chrono's range.
    pub fn instant(&self) -> Option<DateTime<Utc>> {
        DateTime::from_timestamp(self.now(), 0)
    }
}
