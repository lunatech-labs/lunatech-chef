//! "Today" for the whole service. The production JVM runs in Europe/Amsterdam (Q-1-05), so the
//! legacy's `LocalDate.now()` is the Amsterdam date. Injected so the parity harness can pin it
//! (ADR-002 amendment 1). This file holds the only wall-clock read of the service.

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Europe::Amsterdam;

/// Every wall-time read of the service goes through this trait (checked by
/// `tests/architecture.rs`): "today" for the business rules, and `now()` for the cron loop and
/// token time checks. Monotonic `std::time::Instant` for sleeping and timeouts is not wall time.
pub trait Clock: Send + Sync {
    /// The current instant.
    fn now(&self) -> DateTime<Utc>;
    /// The current date in Europe/Amsterdam (the legacy JVM zone).
    fn today(&self) -> NaiveDate {
        self.now().with_timezone(&Amsterdam).date_naive()
    }
}

/// The production clock: the current date in Europe/Amsterdam.
#[derive(Debug, Clone, Copy, Default)]
pub struct AmsterdamClock;

impl Clock for AmsterdamClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

/// A clock pinned to one instant, for tests and the parity harness.
#[derive(Debug, Clone, Copy)]
pub struct FixedClock(pub DateTime<Utc>);

impl FixedClock {
    /// Noon in Europe/Amsterdam on `date`, so `today()` is `date`.
    pub fn on(date: NaiveDate) -> FixedClock {
        let noon = date.and_hms_opt(12, 0, 0).unwrap_or_default();
        let instant = noon
            .and_local_timezone(Amsterdam)
            .single()
            .map(|t| t.with_timezone(&Utc));
        FixedClock(instant.unwrap_or_else(|| noon.and_utc()))
    }
}

impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_clock_returns_its_date() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        assert_eq!(FixedClock::on(d).today(), d);
    }

    #[test]
    fn today_is_the_amsterdam_date() {
        // 23:30 UTC on 13 Dec is 00:30 on 14 Dec in Amsterdam (UTC+1).
        let t = DateTime::parse_from_rfc3339("2026-12-13T23:30:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(
            FixedClock(t).today(),
            NaiveDate::from_ymd_opt(2026, 12, 14).unwrap()
        );
    }

    #[test]
    fn amsterdam_clock_is_within_a_day_of_utc() {
        let utc = chrono::Utc::now().date_naive();
        let ams = AmsterdamClock.today();
        assert!((ams - utc).num_days().abs() <= 1);
    }
}
