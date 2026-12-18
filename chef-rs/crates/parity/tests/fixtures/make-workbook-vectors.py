"""Builds workbook-vectors.json: crafted .xlsx files, the dump the capture's own `dump_xlsx`
(`.modernisation/golden/capture/capture.py:139-167`) gives for each, and `base64.b64decode`
results. Run: python3 make-workbook-vectors.py (writes next to this file). Test data only."""
import base64, binascii, io, json, random, re, sys, zipfile
import xml.etree.ElementTree as ET
from pathlib import Path

here = Path(__file__).resolve().parent
src = (here / "../../../../../.modernisation/golden/capture/capture.py").resolve().read_text()
m = re.search(r"^def dump_xlsx\(blob\):.*?^    return out\n", src, re.S | re.M)
ns = {"zipfile": zipfile, "io": io, "ET": ET}
exec(m.group(0), ns)
dump_xlsx = ns["dump_xlsx"]

MAIN = "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
PKG = "http://schemas.openxmlformats.org/package/2006/relationships"


def xlsx(sheets, shared=None, rels=None, workbook=None, extra=None, wb_prefix="", sst=True):
    """sheets: list of (name, part, xml_body, rid); rels: dict rid -> target."""
    z = io.BytesIO()
    with zipfile.ZipFile(z, "w", zipfile.ZIP_DEFLATED) as f:
        f.writestr("[Content_Types].xml", "<Types/>")
        if shared is not None and sst:
            f.writestr("xl/sharedStrings.xml", shared)
        rel_items = "".join('<Relationship Id="%s" Target="%s" Type="x"/>' % (rid, t) for rid, t in (rels or {}).items())
        f.writestr("xl/_rels/workbook.xml.rels", '<Relationships xmlns="%s">%s</Relationships>' % (PKG, rel_items))
        if workbook is None:
            items = "".join('<sheet name="%s" sheetId="%d" r:id="%s"/>' % (n, i + 1, rid) for i, (n, _, _, rid) in enumerate(sheets))
            workbook = '<workbook xmlns="%s" xmlns:r="%s"><sheets>%s</sheets></workbook>' % (MAIN, REL, items)
        f.writestr("xl/workbook.xml", workbook)
        for _, part, body, _ in sheets:
            f.writestr(part, '<worksheet xmlns="%s"><sheetData>%s</sheetData></worksheet>' % (MAIN, body))
        for k, v in (extra or {}).items():
            f.writestr(k, v)
    return z.getvalue()


def sst(*items):
    return '<sst xmlns="%s">%s</sst>' % (MAIN, "".join(items))


cases = []


def add(name, blob, error=False):
    entry = {"name": name, "xlsx_b64": base64.b64encode(blob).decode()}
    try:
        entry["expected"] = dump_xlsx(blob)
        assert not error, name + ": python did not fail"
    except Exception as e:  # noqa: BLE001 - the vector records that the capture's dump fails
        assert error, name + ": python failed: %r" % e
        entry["error"] = True
    cases.append(entry)


rows = lambda *cells: '<row r="1">%s</row>' % "".join(cells)
s1 = ("Sheet1", "xl/worksheets/sheet1.xml")

add("plain shared strings", xlsx([("Week 46", "xl/worksheets/sheet1.xml", rows('<c r="A1" t="s"><v>0</v></c>', '<c r="B1" t="s"><v>1</v></c>'), "rId1")],
    shared=sst("<si><t>Week number:</t></si>", "<si><t>46</t></si>"), rels={"rId1": "worksheets/sheet1.xml"}))
add("non-si children of the shared strings part are not strings", xlsx([("S", "xl/worksheets/sheet1.xml", rows('<c r="A1" t="s"><v>0</v></c>', '<c r="B1" t="s"><v>1</v></c>'), "rId1")],
    shared=sst("<si><t>a</t></si>", "<foo><t>junk</t></foo>", "<si><t>b</t></si>"), rels={"rId1": "worksheets/sheet1.xml"}))
add("rich text and phonetic text", xlsx([("S", "xl/worksheets/sheet1.xml", rows('<c r="A1" t="s"><v>0</v></c>', '<c r="A2" t="s"><v>1</v></c>'), "rId1")],
    shared=sst('<si><r><t>Hel</t></r><r><t xml:space="preserve">lo </t></r><r><t>world</t></r></si>', '<si><t>base</t><rPh sb="0" eb="1"><t>ruby</t></rPh></si>'),
    rels={"rId1": "worksheets/sheet1.xml"}))
add("every cell type", xlsx([("T", "xl/worksheets/sheet1.xml", rows(
    '<c r="A1" t="inlineStr"><is><t>inline</t></is></c>', '<c r="B1" t="inlineStr"><is><r><t>in</t></r><r><t>line</t></r></is></c>',
    '<c r="C1" t="n"><v>46.0</v></c>', '<c r="D1"><v>47</v></c>', '<c r="E1" t="str"><v>formula text</v></c>',
    '<c r="F1" t="b"><v>1</v></c>', '<c r="G1" t="e"><v>#DIV/0!</v></c>', '<c r="H1" t="s"><v>0</v></c>',
    '<c r="I1"><v/></c>', '<c r="J1"><v></v></c>', '<c r="K1"/>', '<c r="L1"><f>1+1</f><v>2</v></c>', '<c r="M1"><v> 5 </v></c>', '<c r="N1" t="inlineStr"><is><t></t></is></c>'), "rId1")],
    shared=sst("<si><t></t></si>"), rels={"rId1": "worksheets/sheet1.xml"}))
add("two sheets, workbook order differs from file order", xlsx([
    ("Second", "xl/worksheets/sheet2.xml", rows('<c r="A1" t="inlineStr"><is><t>two</t></is></c>'), "rId2"),
    ("First", "xl/worksheets/sheet1.xml", rows('<c r="A1" t="inlineStr"><is><t>one</t></is></c>'), "rId1")],
    rels={"rId1": "worksheets/sheet1.xml", "rId2": "worksheets/sheet2.xml"}))
add("absolute and prefixed targets", xlsx([
    ("A", "xl/worksheets/a.xml", rows('<c r="A1" t="inlineStr"><is><t>abs</t></is></c>'), "rId1"),
    ("B", "xl/worksheets/b.xml", rows('<c r="A1" t="inlineStr"><is><t>xl</t></is></c>'), "rId2"),
    ("C", "xl/worksheets/c.xml", rows('<c r="A1" t="inlineStr"><is><t>slashes</t></is></c>'), "rId3")],
    rels={"rId1": "/xl/worksheets/a.xml", "rId2": "xl/worksheets/b.xml", "rId3": "//xl/worksheets/c.xml"}))
add("other namespace prefixes", xlsx([("P", "xl/worksheets/unused.xml", "", "rId1")],
    rels={"rId1": "worksheets/sheet1.xml"},
    workbook='<x:workbook xmlns:x="%s" xmlns:rel="%s"><x:sheets><x:sheet name="P" sheetId="1" rel:id="rId1"/></x:sheets></x:workbook>' % (MAIN, REL),
    extra={"xl/worksheets/sheet1.xml": '<x:worksheet xmlns:x="%s"><x:sheetData><x:row><x:c r="A1" t="inlineStr"><x:is><x:t>prefixed</x:t></x:is></x:c></x:row></x:sheetData></x:worksheet>' % MAIN}))
add("entities, character references, CRLF, CDATA", xlsx([("E", "xl/worksheets/sheet1.xml", rows(
    '<c r="A1" t="inlineStr"><is><t>a &amp; b &lt;c&gt; &#233; &#x20AC; &quot;q&quot; &apos;s&apos;</t></is></c>',
    '<c r="B1" t="inlineStr"><is><t>line1\r\nline2\rline3</t></is></c>', '<c r="C1" t="inlineStr"><is><t><![CDATA[<raw> & text]]></t></is></c>',
    '<c r="D1"><v>1&amp;2</v></c>'), "rId1")], rels={"rId1": "worksheets/sheet1.xml"}))
add("duplicate reference keeps the last, nested cells and rows", xlsx([("D", "xl/worksheets/sheet1.xml",
    rows('<c r="A1" t="inlineStr"><is><t>first</t></is></c>') + '<row r="2"><c r="A1" t="inlineStr"><is><t>last</t></is></c><c r="Z9"><v>9</v></c></row>', "rId1")],
    rels={"rId1": "worksheets/sheet1.xml"}))
add("no shared strings part, empty sheet", xlsx([("Empty", "xl/worksheets/sheet1.xml", "", "rId1")], rels={"rId1": "worksheets/sheet1.xml"}))
add("a sheet without a name", xlsx([("", "xl/worksheets/sheet1.xml", rows('<c r="A1"><v>1</v></c>'), "rId1")], rels={"rId1": "worksheets/sheet1.xml"},
    workbook='<workbook xmlns="%s" xmlns:r="%s"><sheets><sheet sheetId="1" r:id="rId1"/></sheets></workbook>' % (MAIN, REL)))
add("cells at any depth", xlsx([("N", "xl/worksheets/sheet1.xml", '<foo><bar><c r="A1" t="inlineStr"><is><t>deep</t></is></c></bar></foo>', "rId1")],
    rels={"rId1": "worksheets/sheet1.xml"}))
# failures
add("a sheet with an unprefixed id only", xlsx([("S", "xl/worksheets/sheet1.xml", "", "rId1")], rels={"rId1": "worksheets/sheet1.xml"},
    workbook='<workbook xmlns="%s" xmlns:r="%s"><sheets><sheet name="S" sheetId="1" id="rId1"/></sheets></workbook>' % (MAIN, REL)), error=True)
add("shared string index out of range", xlsx([("S", "xl/worksheets/sheet1.xml", rows('<c r="A1" t="s"><v>7</v></c>'), "rId1")],
    shared=sst("<si><t>x</t></si>"), rels={"rId1": "worksheets/sheet1.xml"}), error=True)
add("shared string cell without an index", xlsx([("S", "xl/worksheets/sheet1.xml", rows('<c r="A1" t="s"><v/></c>'), "rId1")],
    shared=sst("<si><t>x</t></si>"), rels={"rId1": "worksheets/sheet1.xml"}), error=True)
add("unknown relationship", xlsx([("S", "xl/worksheets/sheet1.xml", "", "rId9")], rels={"rId1": "worksheets/sheet1.xml"}), error=True)
add("target part missing", xlsx([("S", "xl/worksheets/sheet1.xml", "", "rId1")], rels={"rId1": "worksheets/nowhere.xml"}), error=True)
add("malformed sheet", xlsx([("S", "xl/worksheets/sheet1.xml", "<row><c r='A1'>", "rId1")], rels={"rId1": "worksheets/sheet1.xml"}), error=True)
add("undefined entity", xlsx([("S", "xl/worksheets/sheet1.xml", rows('<c r="A1" t="inlineStr"><is><t>&nbsp;</t></is></c>'), "rId1")], rels={"rId1": "worksheets/sheet1.xml"}), error=True)
buf = io.BytesIO()
with zipfile.ZipFile(buf, "w") as f:
    f.writestr("hello.txt", "no workbook here")
add("zip without a workbook", buf.getvalue(), error=True)

b64 = []
for raw in [b"QQ==", b"QUI=", b"QUJD", b"QUJD\nREVG\n", b"QU JD", b"QQ", b"QQ=", b"Q", b"QUJDRA", b"QUJDRA=", b"QUJDRA==", b"QQ==QUJD", b"QQ==junk", b"=", b"", b"****", b"QUJD!REVG", b"QUJD-REVG", b"QUJD\r\nREVG==", b"QQ===", b"Q=Q=", b"UEsDBBQ=", b"AAAA=BBBB", b"=AAAA", b"A=AAA", b"AAAA====AAAA", b"QQ==\nQUJD", b"QUJDRA==\n"]:
    try:
        b64.append({"input": raw.decode("latin1"), "bytes_hex": base64.b64decode(raw).hex()})
    except (binascii.Error, ValueError):
        b64.append({"input": raw.decode("latin1"), "error": True})

rng = random.Random(7)
for _ in range(400):
    raw = "".join(rng.choice("AQJD=\n! +/") for _ in range(rng.randint(0, 12))).encode()
    try:
        b64.append({"input": raw.decode("latin1"), "bytes_hex": base64.b64decode(raw).hex()})
    except (binascii.Error, ValueError):
        b64.append({"input": raw.decode("latin1"), "error": True})

(here / "workbook-vectors.json").write_text(json.dumps({"python": sys.version, "workbooks": cases, "base64": b64}, indent=1, sort_keys=True))
print(len(cases), "workbooks,", len(b64), "base64 vectors")
