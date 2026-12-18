//! U-07: the report model and the workbook, against the legacy's own `ExcelService` (POI) through
//! `fixtures/jvm/oracle-weeks.jsh`: the week number of every day of 2020-2031, and for 13 sets of
//! rows the sheets and cells the legacy writes. The Rust model (`domain::report`) and the bytes
//! (`integrations::workbook`, read back with the harness's `dump_xlsx`) must give the same.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use std::collections::BTreeMap;
use std::io::Read;

use chef::domain::report::{
    AttendeeReportEntry, Workbook, WorkbookWriter, build_workbook, month_window, week_number,
};
use chef::integrations::workbook::XlsxWriter;
use chrono::NaiveDate;
use parity::doubles::workbook::dump_xlsx;
use serde_json::Value;

fn oracle() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/jvm/jvm-oracle-weeks.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn day(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn entries(case: &Value) -> Vec<AttendeeReportEntry> {
    case["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| AttendeeReportEntry {
            date: day(r[0].as_str().unwrap()),
            name: r[1].as_str().unwrap().to_owned(),
            city: r[2].as_str().unwrap().to_owned(),
            external_attendees: r[3].as_i64().unwrap() as i32,
        })
        .collect()
}

/// The non-empty cells of a model sheet, as the dump reads them.
fn model_cells(book: &Workbook) -> Vec<(String, BTreeMap<String, String>)> {
    book.sheets
        .iter()
        .map(|s| {
            let cells = s
                .cells
                .iter()
                .filter(|c| !c.text.is_empty())
                .map(|c| (a1(c.row, c.col), c.text.clone()))
                .collect();
            (s.name.clone(), cells)
        })
        .collect()
}

fn a1(row: u32, col: u16) -> String {
    let mut letters = String::new();
    let mut c = u32::from(col) + 1;
    while c > 0 {
        letters.insert(0, char::from(b'A' + ((c - 1) % 26) as u8));
        c = (c - 1) / 26;
    }
    format!("{letters}{}", row + 1)
}

fn oracle_cells(case: &Value) -> Vec<(String, BTreeMap<String, String>)> {
    case["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            let cells = s["cells"]
                .as_object()
                .unwrap()
                .iter()
                .filter(|(_, v)| !v.as_str().unwrap().is_empty())
                .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
                .collect();
            (s["name"].as_str().unwrap().to_owned(), cells)
        })
        .collect()
}

#[test]
fn the_oracle_was_made_for_en_nl() {
    assert_eq!(oracle()["locale"], "en_NL");
}

#[test]
fn the_week_of_every_day_of_2020_to_2031_is_the_legacys() {
    let o = oracle();
    let weeks = o["weeks"].as_object().unwrap();
    assert_eq!(weeks.len(), 4383);
    for (d, w) in weeks {
        assert_eq!(u64::from(week_number(day(d))), w.as_u64().unwrap(), "{d}");
    }
}

#[test]
fn the_model_is_what_the_legacy_writes_for_every_oracle_case() {
    let o = oracle();
    let cases = o["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 13);
    for (i, case) in cases.iter().enumerate() {
        let book = build_workbook(&entries(case));
        assert_eq!(model_cells(&book), oracle_cells(case), "case {i}");
    }
}

/// Excel's `_xHHHH_` escape, decoded (`dump_xlsx` returns the file's text as it is stored; POI and
/// the writer both store a carriage return as `_x000D_`).
fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(at) = rest.find("_x") {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let code = tail
            .get(2..6)
            .filter(|h| h.chars().all(|c| c.is_ascii_hexdigit()) && tail.get(6..7) == Some("_"))
            .and_then(|h| u32::from_str_radix(h, 16).ok())
            .and_then(char::from_u32);
        match code {
            Some(c) => {
                out.push(c);
                rest = &tail[7..];
            }
            None => {
                out.push_str("_x");
                rest = &tail[2..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn dumped(bytes: &[u8]) -> Vec<(String, BTreeMap<String, String>)> {
    dump_xlsx(bytes)
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            let cells = s["cells"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), unescape(v.as_str().unwrap())))
                .collect();
            (s["sheet"].as_str().unwrap().to_owned(), cells)
        })
        .collect()
}

#[test]
fn the_bytes_read_back_as_the_legacys_workbook_for_every_oracle_case() {
    let o = oracle();
    for (i, case) in o["cases"].as_array().unwrap().iter().enumerate() {
        let bytes = XlsxWriter.write(&build_workbook(&entries(case))).unwrap();
        assert_eq!(dumped(&bytes), oracle_cells(case), "case {i}");
    }
}

/// The bold cells of the first sheet, read from the zip (`dump_xlsx` ignores styles).
fn bold_cells(bytes: &[u8]) -> Vec<String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut read = |name: &str| {
        let mut s = String::new();
        zip.by_name(name).unwrap().read_to_string(&mut s).unwrap();
        s
    };
    let styles = read("xl/styles.xml");
    let sheet = read("xl/worksheets/sheet1.xml");
    let fonts: Vec<&str> = styles
        .split("<fonts")
        .nth(1)
        .unwrap()
        .split("</fonts>")
        .next()
        .unwrap()
        .split("<font>")
        .skip(1)
        .collect();
    let xfs: Vec<&str> = styles
        .split("<cellXfs")
        .nth(1)
        .unwrap()
        .split("</cellXfs>")
        .next()
        .unwrap()
        .split("<xf ")
        .skip(1)
        .collect();
    let attr = |tag: &str, name: &str| -> Option<usize> {
        let at = tag.find(&format!("{name}=\""))? + name.len() + 2;
        tag[at..].split('"').next()?.parse().ok()
    };
    sheet
        .split("<c ")
        .skip(1)
        .filter_map(|c| {
            let r = c.split("r=\"").nth(1)?.split('"').next()?.to_owned();
            let s = attr(c.split('>').next()?, "s").unwrap_or(0);
            let font = attr(xfs.get(s)?, "fontId").unwrap_or(0);
            fonts.get(font)?.contains("<b/>").then_some(r)
        })
        .collect()
}

#[test]
fn the_header_and_the_block_labels_are_bold_and_the_names_are_not() {
    let o = oracle();
    for (i, case) in o["cases"].as_array().unwrap().iter().enumerate() {
        let rows = entries(case);
        if rows.is_empty() {
            continue;
        }
        let bytes = XlsxWriter.write(&build_workbook(&rows)).unwrap();
        let mut ours = bold_cells(&bytes);
        ours.sort();
        let mut legacy: Vec<String> = case["sheets"][0]["bold"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        legacy.sort();
        assert_eq!(ours, legacy, "case {i}");
    }
}

#[test]
fn an_empty_report_is_one_sheet_without_a_cell() {
    let book = build_workbook(&[]);
    assert_eq!(book.sheets.len(), 1);
    assert_eq!(book.sheets[0].name, "No attendants");
    assert!(book.sheets[0].cells.is_empty());
    let bytes = XlsxWriter.write(&book).unwrap();
    assert_eq!(
        dumped(&bytes),
        vec![("No attendants".into(), BTreeMap::new())]
    );
}

#[test]
fn control_characters_and_markup_in_a_name_are_written_and_read_back() {
    let name = |n: &str| AttendeeReportEntry {
        date: day("2026-12-15"),
        name: n.into(),
        city: "Rotterdam".into(),
        external_attendees: 0,
    };
    // one block per name would need several cities: one city, names under each other
    let rows: Vec<_> = [
        "a\u{1}b",
        "c\td",
        "e\nf",
        "g\rh",
        "_x0041_",
        " lead",
        "trail ",
        "A & <B> \"q\"",
    ]
    .iter()
    .map(|n| name(n))
    .collect();
    let bytes = XlsxWriter.write(&build_workbook(&rows)).unwrap();
    let cells = &dumped(&bytes)[0].1;
    // not the legacy's reading: POI gives `?` for the raw control character and `A` for a literal
    // `_x0041_` (accepted differences, listed in the report); here both come back as written
    for (i, want) in [
        "a\u{1}b",
        "c\td",
        "e\nf",
        "g\rh",
        "_x0041_",
        " lead",
        "trail ",
        "A & <B> \"q\"",
    ]
    .iter()
    .enumerate()
    {
        let at = format!("A{}", i + 5);
        assert_eq!(cells[&at], *want, "{at}");
    }
}

#[test]
fn the_writers_own_failure_carries_its_message() {
    use chef::domain::report::Sheet;
    let book = Workbook {
        sheets: vec![Sheet {
            name: "x".repeat(32), // a sheet name is 31 characters at most
            cells: vec![],
        }],
    };
    let e = XlsxWriter.write(&book).unwrap_err();
    assert!(!e.0.is_empty(), "{e:?}");
}

#[test]
fn the_window_is_the_first_to_the_last_day_of_the_month() {
    let w = |y, m| month_window(y, m).unwrap().unwrap();
    assert_eq!(w(2026, 12), (day("2026-12-01"), day("2026-12-31")));
    assert_eq!(w(2027, 1), (day("2027-01-01"), day("2027-01-31")));
    assert_eq!(w(2024, 2), (day("2024-02-01"), day("2024-02-29")));
    assert_eq!(w(2023, 2), (day("2023-02-01"), day("2023-02-28")));
    assert_eq!(w(1900, 2), (day("1900-02-01"), day("1900-02-28")));
    assert_eq!(w(2000, 2), (day("2000-02-01"), day("2000-02-29")));
    assert_eq!(w(2023, 4), (day("2023-04-01"), day("2023-04-30")));
    assert_eq!(w(1, 1), (day("0001-01-01"), day("0001-01-31")));
    assert_eq!(w(9999, 12), (day("9999-12-01"), day("9999-12-31")));
    assert_eq!(w(0, 3), (day("0000-03-01"), day("0000-03-31")));
    assert_eq!(w(-1, 12), (day("-0001-12-01"), day("-0001-12-31")));
}

#[test]
fn the_window_errors_have_the_jdks_text_and_the_month_comes_first() {
    let e = |y, m| month_window(y, m).unwrap_err().0;
    let month = |m: i32| format!("Invalid value for MonthOfYear (valid values 1 - 12): {m}");
    let year =
        |y: i64| format!("Invalid value for Year (valid values -999999999 - 999999999): {y}");
    assert_eq!(e(2023, 13), month(13));
    assert_eq!(e(2023, 0), month(0));
    assert_eq!(e(2023, -1), month(-1));
    assert_eq!(e(2023, i32::MIN), month(i32::MIN));
    assert_eq!(e(1_000_000_000, 1), year(1_000_000_000));
    assert_eq!(e(i32::MIN, 1), year(i64::from(i32::MIN)));
    assert_eq!(e(-1_000_000_000, 5), year(-1_000_000_000));
    // both wrong: `withMonth` runs first
    assert_eq!(e(1_000_000_000, 13), month(13));
    // `plusMonths(1)` out of December of the last year
    assert_eq!(e(999_999_999, 12), year(1_000_000_000));
}

#[test]
fn a_year_the_jdk_holds_and_chrono_does_not_is_the_empty_report() {
    assert_eq!(month_window(300_000, 5), Ok(None));
    assert_eq!(month_window(-300_000, 5), Ok(None));
    assert_eq!(month_window(999_999_999, 11), Ok(None));
    assert_eq!(month_window(-999_999_999, 1), Ok(None));
}

#[test]
fn the_blocks_of_a_city_are_sorted_by_date_whatever_the_order_of_the_rows() {
    // the query gives rows by date, so the legacy's `compareBy(city, date)` never has to reorder
    // them; the sort is still the rule (`ExcelService.kt:85`)
    let row = |d: &str, n: &str| AttendeeReportEntry {
        date: day(d),
        name: n.into(),
        city: "Rotterdam".into(),
        external_attendees: 0,
    };
    let book = build_workbook(&[row("2026-12-16", "b"), row("2026-12-15", "a")]);
    let cells: BTreeMap<String, String> = model_cells(&book).remove(0).1;
    assert_eq!(cells["A3"], "Rotterdam (2026-12-15): 1 internal attendees");
    assert_eq!(cells["D3"], "Rotterdam (2026-12-16): 1 internal attendees");
    assert_eq!((cells["A5"].as_str(), cells["D5"].as_str()), ("a", "b"));
}
