//! The monthly report (F-01, E-04): the month window, the rows of the report, and the workbook as
//! a plain cell model. Pure: the bytes are written by a `WorkbookWriter` (`integrations`).
//!
//! Legacy: `ReportService.kt:62-71` (`getTimeInterval`), `ExcelService.kt:27-30` (the week),
//! `ExcelService.kt:62-121` (the sheets and blocks), `ExcelService.kt:123-164` (the cells).

use chrono::{Datelike, NaiveDate};

use super::dates::JavaLocalDate;

/// One row of the report query: `AttendeeReportEntry` (`domain/AttendeeReportEntry.kt`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttendeeReportEntry {
    pub date: NaiveDate,
    pub name: String,
    pub city: String,
    pub external_attendees: i32,
}

/// A `DateTimeException` of the window, with the JDK's message (the route answers it as text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowError(pub String);

const MAX_YEAR: i32 = 999_999_999;

/// The first and the last day of the month: `LocalDate.now().withMonth(month).withYear(year)`, the
/// first of that month, plus one month minus one day (`ReportService.kt:66-70`). The day of "today"
/// never matters (the day is set to 1), so no clock is read.
///
/// The month is checked **before** the year (`withMonth` runs first). `Ok(None)` is a month the
/// JDK accepts and chrono cannot hold (years beyond ±262,142): no lunch can be dated there (the
/// service refuses such dates), so the report is the empty one.
pub fn month_window(year: i32, month: i32) -> Result<Option<(NaiveDate, NaiveDate)>, WindowError> {
    if !(1..=12).contains(&month) {
        return Err(WindowError(format!(
            "Invalid value for MonthOfYear (valid values 1 - 12): {month}"
        )));
    }
    let bad_year = |y: i64| {
        WindowError(format!(
            "Invalid value for Year (valid values -999999999 - 999999999): {y}"
        ))
    };
    if !(-MAX_YEAR..=MAX_YEAR).contains(&year) {
        return Err(bad_year(i64::from(year)));
    }
    // `plusMonths(1)` out of December of the last year the JDK has
    if year == MAX_YEAR && month == 12 {
        return Err(bad_year(i64::from(year) + 1));
    }
    // the month is 1..=12 here
    let m = u32::try_from(month).unwrap_or(0);
    let first = NaiveDate::from_ymd_opt(year, m, 1);
    let next = if m == 12 {
        NaiveDate::from_ymd_opt(year.saturating_add(1), 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, m + 1, 1)
    };
    Ok(first.zip(next).and_then(|(f, n)| Some((f, n.pred_opt()?))))
}

/// The week of the report: ISO weeks, which is what `WeekFields.of(Locale.getDefault())` gives for
/// the production locale `en_NL` (Monday first, four days in the first week; D-1-08, RK-1-04).
pub fn week_number(date: NaiveDate) -> u32 {
    date.iso_week().week()
}

/// One cell: row and column are 0-based, as in the workbook model of the legacy (`A1` is 0, 0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub row: u32,
    pub col: u16,
    pub text: String,
    pub bold: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    pub name: String,
    pub cells: Vec<Cell>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workbook {
    pub sheets: Vec<Sheet>,
}

/// A failure to write the workbook: the message is what the route answers (a 400 text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkbookError(pub String);

/// Writes the bytes of a workbook. Implemented in `integrations`, held by `AppState`.
pub trait WorkbookWriter: Send + Sync {
    fn write(&self, book: &Workbook) -> Result<Vec<u8>, WorkbookError>;
}

/// Java's `String.compareTo`: by UTF-16 code unit (not by code point, not by locale).
fn java_str_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

const COLUMNS_PER_CITY: u16 = 3;
const BLOCK_ROW: u32 = 2;
const USER_DATA_ROW: u32 = 4;

/// `ExcelService.writeReport`: an empty report is one sheet `No attendants` without a cell;
/// otherwise one sheet `Week N` per week number, in the order the weeks first appear in the
/// (date-ordered) rows, each with the header and one block of three columns per (city, date),
/// the blocks sorted by city (Java string order) then date.
///
/// D-1-07: the rows of one city on one day are one block, the guest count is the first row's, and
/// the attendees are counted by row.
pub fn build_workbook(report: &[AttendeeReportEntry]) -> Workbook {
    if report.is_empty() {
        return Workbook {
            sheets: vec![Sheet {
                name: "No attendants".into(),
                cells: vec![],
            }],
        };
    }
    let mut weeks: Vec<(u32, Vec<&AttendeeReportEntry>)> = Vec::new();
    for entry in report {
        let week = week_number(entry.date);
        match weeks.iter_mut().find(|(w, _)| *w == week) {
            Some((_, rows)) => rows.push(entry),
            None => weeks.push((week, vec![entry])),
        }
    }
    let sheets = weeks
        .into_iter()
        .map(|(week, rows)| week_sheet(week, &rows))
        .collect();
    Workbook { sheets }
}

fn week_sheet(week: u32, rows: &[&AttendeeReportEntry]) -> Sheet {
    let cell = |row: u32, col: u16, text: String, bold: bool| Cell {
        row,
        col,
        text,
        bold,
    };
    let mut cells = vec![
        cell(0, 0, "Week number:".into(), true),
        cell(0, 1, week.to_string(), false),
    ];
    let mut blocks: Vec<((&str, NaiveDate), Vec<&AttendeeReportEntry>)> = Vec::new();
    for entry in rows {
        let key = (entry.city.as_str(), entry.date);
        match blocks.iter_mut().find(|(k, _)| *k == key) {
            Some((_, members)) => members.push(entry),
            None => blocks.push((key, vec![entry])),
        }
    }
    blocks.sort_by(|a, b| java_str_cmp(a.0.0, b.0.0).then(a.0.1.cmp(&b.0.1)));
    for (index, ((city, date), members)) in blocks.iter().enumerate() {
        // a column past the workbook's limit is the writer's error (the legacy's POI throws as well)
        let col = u16::try_from(index)
            .unwrap_or(u16::MAX)
            .saturating_mul(COLUMNS_PER_CITY);
        let guests = members.first().map_or(0, |m| m.external_attendees);
        let internal = i64::try_from(members.len()).unwrap_or(i64::MAX);
        let label = format!("{city} ({})", JavaLocalDate::from(*date));
        cells.push(cell(
            BLOCK_ROW,
            col,
            format!("{label}: {internal} internal attendees"),
            true,
        ));
        cells.push(cell(
            BLOCK_ROW,
            col.saturating_add(1),
            format!("{label}: {guests} external attendees"),
            true,
        ));
        cells.push(cell(
            BLOCK_ROW,
            col.saturating_add(2),
            format!("Total: {}", internal.saturating_add(i64::from(guests))),
            true,
        ));
        for (i, member) in members.iter().enumerate() {
            cells.push(cell(
                USER_DATA_ROW.saturating_add(u32::try_from(i).unwrap_or(u32::MAX)),
                col,
                member.name.clone(),
                false,
            ));
        }
    }
    Sheet {
        name: format!("Week {week}"),
        cells,
    }
}

const MONTH_NAMES: [&str; 12] = [
    "JANUARY",
    "FEBRUARY",
    "MARCH",
    "APRIL",
    "MAY",
    "JUNE",
    "JULY",
    "AUGUST",
    "SEPTEMBER",
    "OCTOBER",
    "NOVEMBER",
    "DECEMBER",
];

/// `LocalDate.now().minusMonths(1)` as the monthly job reads it (`MRJob.kt:38-41`): the year and
/// month number, and `Month.name` (English, upper case, whatever the locale). The day is clamped to
/// the shorter month (31 March gives 28 February), which changes nothing here. `None` only before
/// chrono's first date.
pub fn previous_month(today: NaiveDate) -> Option<(i32, u32, &'static str)> {
    let last = today.checked_sub_months(chrono::Months::new(1))?;
    let name = MONTH_NAMES.get(usize::try_from(last.month0()).ok()?)?;
    Some((last.year(), last.month(), name))
}
