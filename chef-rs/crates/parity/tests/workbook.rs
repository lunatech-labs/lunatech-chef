//! U-00b2: the workbook dump, against the five real legacy report bodies of A-18 and against
//! crafted workbooks whose expected dump the capture's own Python `dump_xlsx` computed.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use std::path::PathBuf;

use chrono::NaiveDate;
use parity::doubles::workbook::{b64decode, decode_report_body, dump_xlsx};
use parity::labels::Labels;
use parity::scenario::Scenario;
use parity::{golden_dir, manifest_path};
use serde_json::Value;

fn fixture(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(rel)
}

fn vectors() -> Value {
    serde_json::from_str(&std::fs::read_to_string(fixture("workbook-vectors.json")).unwrap())
        .unwrap()
}

#[test]
fn the_crafted_workbooks_dump_as_the_captures_python_does() {
    let v = vectors();
    let cases = v["workbooks"].as_array().unwrap();
    assert!(cases.len() >= 17);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let blob = b64decode(case["xlsx_b64"].as_str().unwrap().as_bytes()).unwrap();
        let got = dump_xlsx(&blob);
        if case.get("error").is_some() {
            assert!(
                got.is_err(),
                "{name}: python fails, the dump must too: {got:?}"
            );
        } else {
            assert_eq!(got.as_ref().ok(), Some(&case["expected"]), "{name}");
        }
    }
}

#[test]
fn base64_decodes_as_pythons_b64decode_does() {
    let v = vectors();
    for case in v["base64"].as_array().unwrap() {
        let input: Vec<u8> = case["input"]
            .as_str()
            .unwrap()
            .chars()
            .map(|c| u8::try_from(u32::from(c)).unwrap())
            .collect();
        let got = b64decode(&input);
        if case.get("error").is_some() {
            assert!(got.is_err(), "{:?} must fail, got {got:?}", case["input"]);
        } else {
            let hex: String = got
                .as_ref()
                .unwrap_or_else(|e| panic!("{:?}: {e}", case["input"]))
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            assert_eq!(
                hex,
                case["bytes_hex"].as_str().unwrap(),
                "{:?}",
                case["input"]
            );
        }
    }
}

/// The golden `workbook` of a step (`{"base64_xlsx": true, "workbook": [...]}`), as the golden
/// holds it: dates as `D±n`.
fn golden_workbook(step: u32) -> Value {
    let sc = Scenario::load(&golden_dir()).unwrap();
    let s = sc.step(step).unwrap();
    assert!(s.expected.is_workbook(), "step {step}");
    s.expected.body["workbook"].clone()
}

fn real_body(step: u32) -> Vec<u8> {
    std::fs::read(fixture(&format!("workbooks/{step:03}.b64"))).unwrap()
}

/// The dump with its dates as labels (what the loop compares), on `day`.
fn labelled(dump: &Value, day: &str) -> Value {
    let m = parity::manifest::Manifest::load(&manifest_path()).unwrap();
    let mut labels = Labels::new(m.pinned_day, 0);
    labels.set_today(NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap());
    labels.norm(dump)
}

#[test]
fn the_real_legacy_reports_dump_to_the_golden_cells() {
    // the bodies come from a rerun of the capture on 2026-12-15: step 79 holds dates that read
    // D+3 and D+1 at that day (the golden, captured on 2026-12-14, reads D+3 and D+1 too, from
    // its own day), the others hold no relative date or the same offset
    for (step, day) in [
        (79, "2026-12-15"),
        (80, "2026-12-14"),
        (81, "2026-12-14"),
        (118, "2026-12-14"),
        (121, "2026-12-14"),
    ] {
        let dump = decode_report_body(&real_body(step)).unwrap();
        assert_eq!(labelled(&dump, day), golden_workbook(step), "step {step}");
    }
}

#[test]
fn a_real_report_with_nothing_to_show_has_one_sheet_and_no_cells() {
    let dump = decode_report_body(&real_body(81)).unwrap();
    assert_eq!(dump[0]["sheet"], "No attendants");
    assert_eq!(dump[0]["cells"], serde_json::json!({}));
}

#[test]
fn what_is_not_a_report_is_an_error_not_a_panic() {
    for body in [&b""[..], b"not base64 at all !!", b"QQ==", b"UEsDBBQ="] {
        assert!(decode_report_body(body).is_err(), "{body:?}");
    }
}

/// A one-sheet xlsx whose sheet part is `sheet_xml`.
fn xlsx_with_sheet(sheet_xml: &str) -> Vec<u8> {
    use std::io::Write;
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    let mut put = |name: &str, body: &str| {
        z.start_file(name, opts).unwrap();
        z.write_all(body.as_bytes()).unwrap();
    };
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    put(
        "xl/workbook.xml",
        &format!(
            r#"<workbook xmlns="{main}" xmlns:r="{rel}"><sheets><sheet name="S" r:id="rId1"/></sheets></workbook>"#
        ),
    );
    put(
        "xl/_rels/workbook.xml.rels",
        r#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#,
    );
    put("xl/worksheets/sheet1.xml", sheet_xml);
    z.finish().unwrap().into_inner()
}

#[test]
fn a_part_nested_absurdly_deep_is_an_error_not_a_stack_overflow() {
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let deep = |n: usize| {
        format!(
            r#"<worksheet xmlns="{main}">{}<c r="A1"><v>1</v></c>{}</worksheet>"#,
            "<a>".repeat(n),
            "</a>".repeat(n)
        )
    };
    let ok = dump_xlsx(&xlsx_with_sheet(&deep(200))).unwrap();
    assert_eq!(ok[0]["cells"]["A1"], "1", "a deep but sane part is read");
    let err = dump_xlsx(&xlsx_with_sheet(&deep(5000))).unwrap_err();
    assert!(err.contains("nested deeper"), "{err}");
}
