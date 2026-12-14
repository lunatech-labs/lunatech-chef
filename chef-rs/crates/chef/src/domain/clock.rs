//! "Today" for the whole service. The production JVM runs in Europe/Amsterdam (Q-1-05), so the
//! legacy's `LocalDate.now()` is the Amsterdam date. Injected so the parity harness can pin it
//! (ADR-002 amendment 1). This file holds the only wall-clock read of the service.

use chrono::NaiveDate;
use chrono_tz::Europe::Amsterdam;

pub trait Clock: Send + Sync {
    fn today(&self) -> NaiveDate;
}

/// The production clock: the current date in Europe/Amsterdam.
#[derive(Debug, Clone, Copy, Default)]
pub struct AmsterdamClock;

impl Clock for AmsterdamClock {
    fn today(&self) -> NaiveDate {
        chrono::Utc::now().with_timezone(&Amsterdam).date_naive()
    }
}

/// A clock pinned to one date, for tests and the parity harness.
#[derive(Debug, Clone, Copy)]
pub struct FixedClock(pub NaiveDate);

impl Clock for FixedClock {
    fn today(&self) -> NaiveDate {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_clock_returns_its_date() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        assert_eq!(FixedClock(d).today(), d);
    }

    #[test]
    fn amsterdam_clock_is_within_a_day_of_utc() {
        let utc = chrono::Utc::now().date_naive();
        let ams = AmsterdamClock.today();
        assert!((ams - utc).num_days().abs() <= 1);
    }
}
