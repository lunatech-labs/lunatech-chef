//! Jackson with `JavaTimeModule` writes `LocalDate` as a `[year, month, day]` array
//! (`Application.kt:196-201`; golden e.g. `A-08/expected/*`). Serialize only: the
//! request-body forms (string, array, epoch day) are decoded in U-00c.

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
