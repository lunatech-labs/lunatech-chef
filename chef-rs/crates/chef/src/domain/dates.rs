//! Dates as the legacy holds them. Jackson with `JavaTimeModule` writes `LocalDate` as a
//! `[year, month, day]` array (`Application.kt:196-201`; golden e.g. `A-08/expected/*`).
//! [`JavaLocalDate`] is `java.time.LocalDate`, whose years go beyond chrono's; the request forms
//! are decoded in `http` (U-00d1, U-00d2b).

use chrono::{Datelike, NaiveDate};
use serde::Serializer;
use serde::ser::SerializeTuple;

/// `#[serde(serialize_with = "dates::ymd")]`
pub fn ymd<S: Serializer>(date: &NaiveDate, s: S) -> Result<S::Ok, S::Error> {
    let mut t = s.serialize_tuple(3)?;
    t.serialize_element(&date.year())?;
    t.serialize_element(&date.month())?;
    t.serialize_element(&date.day())?;
    t.end()
}

/// `#[serde(serialize_with = "dates::ymd_opt")]`: `null` for `None`.
pub fn ymd_opt<S: Serializer>(date: &Option<NaiveDate>, s: S) -> Result<S::Ok, S::Error> {
    match date {
        Some(d) => ymd(d, s),
        None => s.serialize_none(),
    }
}

/// A `java.time.LocalDate`: years ±999,999,999, beyond what chrono holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct JavaLocalDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl From<NaiveDate> for JavaLocalDate {
    /// A database date as the request types of the routes hold it (the jobs build those).
    fn from(d: NaiveDate) -> Self {
        JavaLocalDate {
            year: d.year(),
            month: d.month(),
            day: d.day(),
        }
    }
}

impl JavaLocalDate {
    pub fn to_naive(self) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(self.year, self.month, self.day)
    }
}

impl std::fmt::Display for JavaLocalDate {
    /// `LocalDate.toString`: 4-digit years padded; a `+` above 9999; a `-` below zero.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let y = self.year;
        if y.unsigned_abs() < 1000 {
            if y < 0 {
                write!(f, "-{:04}", y.unsigned_abs())?;
            } else {
                write!(f, "{y:04}")?;
            }
        } else if y > 9999 {
            write!(f, "+{y}")?;
        } else {
            write!(f, "{y}")?;
        }
        write!(f, "-{:02}-{:02}", self.month, self.day)
    }
}

impl JavaLocalDate {
    /// `LocalDate.of(year, month, day)`: years ±999,999,999, a real (proleptic Gregorian) date.
    pub fn of(year: i64, month: i64, day: i64) -> Option<JavaLocalDate> {
        if !(-999_999_999..=999_999_999).contains(&year) || !(1..=12).contains(&month) || day < 1 {
            return None;
        }
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days = match month {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        (day <= days).then_some(JavaLocalDate {
            year: i32::try_from(year).ok()?,
            month: u32::try_from(month).ok()?,
            day: u32::try_from(day).ok()?,
        })
    }

    /// `LocalDate.ofEpochDay(day)`, within `LocalDate`'s range (`EPOCH_DAY` from
    /// -365243219162 to 365241780471), by the civil-from-days algorithm.
    pub fn of_epoch_day(epoch_day: i64) -> Option<JavaLocalDate> {
        if !(-365_243_219_162..=365_241_780_471).contains(&epoch_day) {
            return None;
        }
        let z = epoch_day + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        JavaLocalDate::of(year, month, day)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Serialize;

    #[derive(Serialize)]
    struct Row {
        #[serde(serialize_with = "ymd")]
        date: NaiveDate,
        #[serde(serialize_with = "ymd_opt")]
        next: Option<NaiveDate>,
    }

    #[test]
    fn dates_are_year_month_day_arrays() {
        let row = Row {
            date: NaiveDate::from_ymd_opt(2026, 1, 5).unwrap(),
            next: None,
        };
        assert_eq!(
            serde_json::to_string(&row).unwrap(),
            r#"{"date":[2026,1,5],"next":null}"#
        );
    }
}
