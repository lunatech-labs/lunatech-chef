//! The cell dump of a workbook (`capture.py` `dump_xlsx`, `:139-167`): values only, per sheet, in
//! sheet order. The report endpoint answers **base64 text**; [`decode_report_body`] decodes it as
//! Python's `base64.b64decode` does, then dumps it.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};

use quick_xml::events::Event;
use quick_xml::name::ResolveResult;
use quick_xml::reader::NsReader;
use serde_json::{Value, json};

/// The largest part and the deepest nesting the dump reads: a report is far smaller.
const MAX_PART: usize = 64 * 1024 * 1024;
const MAX_DEPTH: usize = 256;

const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// One element of a parsed part: ElementTree's view (namespace URI, local name, attributes by
/// namespace URI and local name, text before the first child, children).
#[derive(Debug, Default)]
struct El {
    ns: Option<String>,
    name: String,
    attrs: Vec<(Option<String>, String, String)>,
    /// `.text`: the text before the first child element.
    text: Option<String>,
    children: Vec<El>,
}

impl El {
    fn is(&self, ns: &str, name: &str) -> bool {
        self.ns.as_deref() == Some(ns) && self.name == name
    }

    fn attr(&self, ns: Option<&str>, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(n, l, _)| n.as_deref() == ns && l == name)
            .map(|(_, _, v)| v.as_str())
    }

    /// `find("m:x")`: the first direct child in the main namespace.
    fn find(&self, name: &str) -> Option<&El> {
        self.children.iter().find(|c| c.is(MAIN_NS, name))
    }

    /// `iter(tag)`: self and every descendant with this name, in document order.
    fn iter<'a>(&'a self, ns: &str, name: &str, out: &mut Vec<&'a El>) {
        if self.is(ns, name) {
            out.push(self);
        }
        for c in &self.children {
            c.iter(ns, name, out);
        }
    }

    /// `"".join(t.text or "" for t in el.iter("{main}t"))`.
    fn all_text(&self) -> String {
        let mut ts = Vec::new();
        self.iter(MAIN_NS, "t", &mut ts);
        ts.iter().map(|t| t.text.as_deref().unwrap_or("")).collect()
    }
}

fn append_text(stack: &mut [El], s: &str) {
    if let Some(top) = stack.last_mut()
        && top.children.is_empty()
    {
        top.text.get_or_insert_with(String::new).push_str(s);
    }
}

fn predefined(name: &str) -> Option<&'static str> {
    match name {
        "lt" => Some("<"),
        "gt" => Some(">"),
        "amp" => Some("&"),
        "apos" => Some("'"),
        "quot" => Some("\""),
        _ => None,
    }
}

fn owned_ns(r: ResolveResult<'_>) -> Result<Option<String>, String> {
    match r {
        ResolveResult::Unbound => Ok(None),
        ResolveResult::Bound(ns) => Ok(Some(ns.as_ref().to_owned())),
        ResolveResult::Unknown(p) => Err(format!("unbound namespace prefix {p}")),
    }
}

/// Parses a part into a tree: entities and character references resolved, line ends normalised,
/// malformed XML an error (expat's behaviour).
fn parse(xml: &[u8], part: &str) -> Result<El, String> {
    let fail = |e: &dyn std::fmt::Display| format!("{part}: {e}");
    let mut reader = NsReader::from_reader(xml);
    let mut buf = Vec::new();
    let mut stack: Vec<El> = Vec::new();
    let mut root: Option<El> = None;
    loop {
        let (resolved, event) = reader
            .read_resolved_event_into(&mut buf)
            .map_err(|e| fail(&e))?;
        let ns = owned_ns(resolved).map_err(|e| fail(&e))?;
        let empty = matches!(&event, Event::Empty(_));
        match event {
            Event::Start(e) | Event::Empty(e) => {
                if stack.len() >= MAX_DEPTH {
                    return Err(format!("{part}: nested deeper than {MAX_DEPTH}"));
                }
                let mut el = El {
                    ns,
                    name: e.local_name().as_ref().to_owned(),
                    ..El::default()
                };
                let attrs: Vec<(quick_xml::name::QName<'_>, String)> = e
                    .attributes()
                    .map(|a| {
                        let a = a.map_err(|e| fail(&e))?;
                        let v = a.normalized_value(quick_xml::XmlVersion::Implicit1_0);
                        Ok((a.key, v.map_err(|e| fail(&e))?.into_owned()))
                    })
                    .collect::<Result<_, String>>()?;
                for (key, value) in attrs {
                    let (rr, local) = reader.resolver_mut().resolve_attribute(key);
                    let ans = owned_ns(rr).map_err(|e| fail(&e))?;
                    el.attrs.push((ans, local.as_ref().to_owned(), value));
                }
                stack.push(el);
                if empty {
                    close(&mut stack, &mut root);
                }
            }
            Event::End(_) => close(&mut stack, &mut root),
            Event::Text(t) => append_text(&mut stack, &t.xml10_content()),
            Event::CData(c) => append_text(&mut stack, &c.xml10_content()),
            Event::GeneralRef(r) => {
                let text = match r.resolve_char_ref().map_err(|e| fail(&e))? {
                    Some(ch) => ch.to_string(),
                    None => predefined(&r)
                        .ok_or_else(|| fail(&format!("undefined entity &{};", &*r)))?
                        .to_owned(),
                };
                append_text(&mut stack, &text);
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    if !stack.is_empty() {
        return Err(format!("{part}: unclosed element"));
    }
    root.ok_or_else(|| format!("{part}: no root element"))
}

fn close(stack: &mut Vec<El>, root: &mut Option<El>) {
    if let Some(done) = stack.pop() {
        match stack.last_mut() {
            Some(parent) => parent.children.push(done),
            None => *root = Some(done),
        }
    }
}

fn part(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<Vec<u8>, String> {
    let f = zip.by_name(name).map_err(|e| format!("{name}: {e}"))?;
    let mut out = Vec::new();
    f.take(MAX_PART as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|e| format!("{name}: {e}"))?;
    if out.len() > MAX_PART {
        return Err(format!("{name}: larger than {MAX_PART} bytes"));
    }
    Ok(out)
}

/// The cells of every sheet of an `.xlsx`, as `[{"sheet": name, "cells": {"A1": "text"}}]`.
pub fn dump_xlsx(blob: &[u8]) -> Result<Value, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(blob)).map_err(|e| format!("not a zip: {e}"))?;
    let mut shared: Vec<String> = Vec::new();
    if zip.index_for_name("xl/sharedStrings.xml").is_some() {
        let sst = parse(
            &part(&mut zip, "xl/sharedStrings.xml")?,
            "xl/sharedStrings.xml",
        )?;
        shared = sst
            .children
            .iter()
            .filter(|c| c.is(MAIN_NS, "si"))
            .map(El::all_text)
            .collect();
    }
    let rels_xml = parse(
        &part(&mut zip, "xl/_rels/workbook.xml.rels")?,
        "xl/_rels/workbook.xml.rels",
    )?;
    let rels: BTreeMap<String, String> = rels_xml
        .children
        .iter()
        .filter_map(|r| {
            Some((
                r.attr(None, "Id")?.to_owned(),
                r.attr(None, "Target")?.to_owned(),
            ))
        })
        .collect();
    let workbook = parse(&part(&mut zip, "xl/workbook.xml")?, "xl/workbook.xml")?;
    let sheets = workbook
        .find("sheets")
        .ok_or_else(|| "xl/workbook.xml: no sheets".to_owned())?;
    let mut out = Vec::new();
    for sh in &sheets.children {
        let rid = sh
            .attr(Some(REL_NS), "id")
            .ok_or_else(|| "a sheet without r:id".to_owned())?;
        let target = rels
            .get(rid)
            .ok_or_else(|| format!("no relationship {rid}"))?;
        let target = target.trim_start_matches('/');
        let target = if target.starts_with("xl/") {
            target.to_owned()
        } else {
            format!("xl/{target}")
        };
        let sheet = parse(&part(&mut zip, &target)?, &target)?;
        let mut cells: BTreeMap<String, Value> = BTreeMap::new();
        let mut all = Vec::new();
        sheet.iter(MAIN_NS, "c", &mut all);
        for c in all {
            let v = c.find("v");
            let value: Option<String> = match (c.attr(None, "t"), v) {
                (Some("s"), Some(v)) => {
                    let idx = v
                        .text
                        .as_deref()
                        .ok_or_else(|| "a shared string cell without an index".to_owned())?;
                    let idx: usize = idx
                        .trim()
                        .parse()
                        .map_err(|_| format!("bad shared string index {idx:?}"))?;
                    Some(
                        shared
                            .get(idx)
                            .ok_or_else(|| format!("shared string {idx} does not exist"))?
                            .clone(),
                    )
                }
                (Some("inlineStr"), _) if c.find("is").is_some() => c.find("is").map(El::all_text),
                _ => v.and_then(|v| v.text.clone()),
            };
            if let (Some(r), Some(value)) = (c.attr(None, "r"), value)
                && !value.is_empty()
            {
                cells.insert(r.to_owned(), Value::String(value));
            }
        }
        out.push(json!({
            "sheet": sh.attr(None, "name").map_or(Value::Null, |n| Value::String(n.to_owned())),
            "cells": cells,
        }));
    }
    Ok(Value::Array(out))
}

/// `base64.b64decode(data)` (not strict) as CPython 3.15 answers it (the vectors say so, 400 random
/// strings included): characters outside the alphabet, newlines included, are discarded; a `=`
/// anywhere is ignored, except that the data characters must make whole groups: a remainder of
/// 2 or 3 needs that many `=` after the last data character, a remainder of 1 is an error.
pub fn b64decode(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut sextets: Vec<u8> = Vec::with_capacity(data.len());
    let mut trailing_pads = 0usize;
    for &b in data {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => {
                trailing_pads += 1;
                continue;
            }
            _ => continue,
        };
        trailing_pads = 0;
        sextets.push(v);
    }
    let rest = sextets.len() % 4;
    if rest == 1 || (rest > 1 && trailing_pads < 4 - rest) {
        return Err("incorrect padding".into());
    }
    let mut out = Vec::with_capacity(sextets.len() * 3 / 4);
    for q in sextets.chunks(4) {
        let n = q.iter().fold(0u32, |a, &s| (a << 6) | u32::from(s)) << (6 * (4 - q.len()));
        out.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8, n as u8][..q.len() - 1]);
    }
    Ok(out)
}

/// The body of a report answer: base64 text of an `.xlsx`, dumped.
pub fn decode_report_body(body: &[u8]) -> Result<Value, String> {
    dump_xlsx(&b64decode(body)?)
}
