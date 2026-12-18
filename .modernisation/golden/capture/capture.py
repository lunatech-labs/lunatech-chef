"""Golden-dataset capture for Lunatech Chef (legacy, baseline aa5c15a).

Plays ONE stateful scenario against a LOCAL legacy instance started by run-legacy.sh
and writes, per interface, the request (inputs/) and the observed response (expected/).

Stdlib only. Synthetic data only (dev-realm fixture users, invented offices and dishes).

Normalisation, so that a capture on another day or another database compares:
  * every UUID is replaced by a stable label such as {{office:Rotterdam}} or {{UUID?}};
  * every date (ISO text or Jackson [y, m, d] array) is replaced by D+n relative to the
    capture day (Europe/Amsterdam).
Nothing else is masked: ordering, texts, status codes and content types are kept as observed.
Which differences are allowed is decided in parity.md, not here.
"""

import argparse
import base64
import datetime as dt
import hashlib
import hmac
import io
import json
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid as uuidlib
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

KEYCLOAK = "http://localhost:58081/realms/lunatech/protocol/openid-connect/token"
MAILPIT = "http://localhost:58025/api/v1"
SLACK_SECRET = "golden-capture-signing-secret"  # matches capture.conf, test-only
PASSWORD = "lunachef"  # dev realm fixture password (CLAUDE.md), not a real credential

UUID_RE = re.compile(r"[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}")
DATE_RE = re.compile(r"\b(20\d\d)-(\d\d)-(\d\d)\b")

TODAY = dt.datetime.now(dt.timezone(dt.timedelta(hours=1))).date()  # refined in main()


def d(n):
    return TODAY + dt.timedelta(days=n)


class Labels:
    def __init__(self):
        self.by_uuid = {}

    def add(self, uid, label):
        if uid:
            self.by_uuid[str(uid).lower()] = label

    def _date(self, y, m, dd):
        try:
            delta = (dt.date(int(y), int(m), int(dd)) - TODAY).days
        except ValueError:
            return None
        return "D" + ("+" if delta >= 0 else "") + str(delta)

    def _label(self, uid):
        uid = uid.lower()
        if uid not in self.by_uuid:
            # Created by the system and never named by the scenario: stable by first appearance.
            self.unknown = getattr(self, "unknown", 0) + 1
            self.by_uuid[uid] = "new-%d" % self.unknown
        return self.by_uuid[uid]

    def text(self, s):
        s = UUID_RE.sub(lambda m: "{{" + self._label(m.group(0)) + "}}", s)
        return DATE_RE.sub(lambda m: self._date(*m.groups()) or m.group(0), s)

    def norm(self, o):
        if isinstance(o, str):
            return self.text(o)
        if isinstance(o, list):
            if len(o) == 3 and all(isinstance(x, int) for x in o) and 2000 <= o[0] <= 2100 and 1 <= o[1] <= 12:
                lab = self._date(*o)
                if lab:
                    return lab
            return [self.norm(x) for x in o]
        if isinstance(o, dict):
            return {k: self.norm(v) for k, v in o.items()}
        return o


L = Labels()


class Http:
    def __init__(self, base, raw_dir):
        self.base = base
        self.raw = raw_dir
        self.tokens = {}

    def login(self, who, email):
        data = urllib.parse.urlencode({
            "grant_type": "password", "client_id": "lunachef",
            "username": email, "password": PASSWORD, "scope": "openid",
        }).encode()
        with urllib.request.urlopen(urllib.request.Request(KEYCLOAK, data=data)) as r:
            self.tokens[who] = json.load(r)["access_token"]

    def call(self, method, path, actor=None, body=None, raw_body=None, headers=None):
        h = dict(headers or {})
        data = None
        if body is not None:
            data = json.dumps(body).encode()
            h["Content-Type"] = "application/json"
        if raw_body is not None:
            data = raw_body.encode()
        if actor:
            h["Authorization"] = "Bearer " + self.tokens[actor]
        req = urllib.request.Request(self.base + path, data=data, method=method, headers=h)
        try:
            with urllib.request.urlopen(req, timeout=30) as r:
                return r.status, r.headers.get("Content-Type", ""), r.read()
        except urllib.error.HTTPError as e:
            return e.code, e.headers.get("Content-Type", ""), e.read()


def parse_body(ctype, raw):
    if not raw:
        return None
    if "json" in ctype:
        try:
            return json.loads(raw)
        except ValueError:
            pass
    try:
        return raw.decode()
    except UnicodeDecodeError:
        return {"binary_bytes": len(raw)}


def dump_xlsx(blob):
    """Cell values per sheet, in sheet order. Values only: styles and bytes are not compared."""
    ns = {"m": "http://schemas.openxmlformats.org/spreadsheetml/2006/main",
          "r": "http://schemas.openxmlformats.org/officeDocument/2006/relationships"}
    z = zipfile.ZipFile(io.BytesIO(blob))
    shared = []
    if "xl/sharedStrings.xml" in z.namelist():
        for si in ET.fromstring(z.read("xl/sharedStrings.xml")).findall("m:si", ns):
            shared.append("".join(t.text or "" for t in si.iter("{%s}t" % ns["m"])))
    rels = {r.get("Id"): r.get("Target") for r in ET.fromstring(z.read("xl/_rels/workbook.xml.rels"))}
    out = []
    for sh in ET.fromstring(z.read("xl/workbook.xml")).find("m:sheets", ns):
        target = rels[sh.get("{%s}id" % ns["r"])].lstrip("/")
        target = target if target.startswith("xl/") else "xl/" + target
        cells = {}
        for c in ET.fromstring(z.read(target)).iter("{%s}c" % ns["m"]):
            t = c.get("t")
            v = c.find("m:v", ns)
            isv = c.find("m:is", ns)
            if t == "s" and v is not None:
                val = shared[int(v.text)]
            elif t == "inlineStr" and isv is not None:
                val = "".join(x.text or "" for x in isv.iter("{%s}t" % ns["m"]))
            else:
                val = v.text if v is not None else None
            if val not in (None, ""):
                cells[c.get("r")] = val
        out.append({"sheet": sh.get("name"), "cells": cells})
    return out


class Recorder:
    def __init__(self, http, out, raw):
        self.http, self.out, self.raw = http, Path(out), Path(raw)
        self.step = 0
        self.index = []
        self.pending = []  # normalised at the end, once every label is known

    def case(self, iface, name, method, path, actor=None, body=None, raw_body=None, headers=None, xlsx_b64=False):
        self.step += 1
        status, ctype, raw = self.http.call(method, path, actor, body, raw_body, headers)
        parsed = parse_body(ctype, raw)
        stem = "%03d-%s" % (self.step, name)
        (self.raw / (stem + ".body")).write_bytes(raw)
        expected = {"status": status, "contentType": ctype, "body": parsed}
        if xlsx_b64 and status == 200:
            expected["body"] = {"base64_xlsx": True, "workbook": dump_xlsx(base64.b64decode(raw))}
        inp = {"step": self.step, "actor": actor or "anonymous", "method": method,
               "path": path, "body": body}
        if raw_body is not None:
            inp["rawBody"] = urllib.parse.unquote(raw_body)
        if headers:
            inp["headers"] = {k: ("<computed>" if k.startswith("X-Slack") else v) for k, v in headers.items()}
        self.pending.append((iface, stem, inp, expected))
        print("%-5s %3d %-6s %-55s %s" % (iface, self.step, method, path[:55], status))
        return status, parsed

    def cors_case(self, iface, name, method, path, headers):
        """Records status, body and the CORS-related response headers (names lower-cased)."""
        self.step += 1
        req = urllib.request.Request(self.http.base + path, method=method, headers=headers)
        try:
            with urllib.request.urlopen(req, timeout=30) as r:
                status, hdrs, raw = r.status, r.headers, r.read()
        except urllib.error.HTTPError as e:
            status, hdrs, raw = e.code, e.headers, e.read()
        keep = {}
        for k in hdrs.keys():
            lk = k.lower()
            if lk.startswith("access-control-") or lk in ("vary", "allow"):
                keep[lk] = hdrs.get(k)
        stem = "%03d-%s" % (self.step, name)
        (self.raw / (stem + ".body")).write_bytes(raw)
        expected = {"status": status, "contentType": hdrs.get("Content-Type", ""),
                    "body": parse_body(hdrs.get("Content-Type", ""), raw), "corsHeaders": dict(sorted(keep.items()))}
        inp = {"step": self.step, "actor": "anonymous", "method": method, "path": path, "headers": headers}
        self.pending.append((iface, stem, inp, expected))
        print("%-5s %3d %-6s %-55s %s" % (iface, self.step, method, path[:55], status))

    def raw_case(self, iface, name, method, path, actor=None, headers=None, body=None, record_path=None, note=None,
                 keep_headers=()):
        """Exact control over headers and body bytes (urllib would add a Content-Type)."""
        import http.client
        self.step += 1
        u = urllib.parse.urlsplit(self.http.base)
        conn = http.client.HTTPConnection(u.hostname, u.port, timeout=30)
        h = dict(headers or {})
        if actor:
            h["Authorization"] = "Bearer " + self.http.tokens[actor]
        if body is not None:
            h["Content-Length"] = str(len(body))
        conn.putrequest(method, path, skip_accept_encoding=True)
        for k, v in h.items():
            conn.putheader(k, v)
        conn.endheaders(body)
        r = conn.getresponse()
        raw = r.read()
        status, ctype = r.status, r.getheader("Content-Type", "")
        kept = {k.lower(): r.getheader(k) for k in keep_headers}
        conn.close()
        stem = "%03d-%s" % (self.step, name)
        (self.raw / (stem + ".body")).write_bytes(raw)
        expected = {"status": status, "contentType": ctype, "body": parse_body(ctype, raw)}
        if status == 200 and "spreadsheetml" in ctype:
            expected["body"] = {"base64_xlsx": True, "workbook": dump_xlsx(base64.b64decode(raw))}
        if keep_headers:
            expected["headers"] = kept  # None: the header was absent
        shown = {k: v for k, v in h.items() if k != "Authorization"}
        inp = {"step": self.step, "actor": actor or "anonymous", "method": method, "path": record_path or path,
               "headers": shown, "rawBodyLatin1": body.decode("latin-1") if body is not None else None}
        if note:
            inp["pathEncoding"] = note
        self.pending.append((iface, stem, inp, expected))
        print("%-6s %3d %-6s %-55s %s" % (iface, self.step, method, path[:55], status))
        return status, parse_body(ctype, raw)

    def observe(self, iface, name, inp, expected):
        self.step += 1
        stem = "%03d-%s" % (self.step, name)
        self.pending.append((iface, stem, dict(inp, step=self.step), expected))
        print("%-5s %3d %s" % (iface, self.step, name))

    def flush(self):
        for iface, stem, inp, expected in self.pending:
            self._write(iface, stem, L.norm(inp), L.norm(expected))

    def _write(self, iface, stem, inp, expected):
        for sub, payload in (("inputs", inp), ("expected", expected)):
            p = self.out / iface / sub
            p.mkdir(parents=True, exist_ok=True)
            (p / (stem + ".json")).write_text(json.dumps(payload, indent=2, ensure_ascii=False, sort_keys=False) + "\n")
        self.index.append((inp["step"], iface, stem))


def find(items, **kw):
    for it in items:
        if all(it.get(k) == v for k, v in kw.items()):
            return it
    raise LookupError("not found: %r" % kw)


def slack_headers(body, ts=None, secret=SLACK_SECRET):
    ts = str(int(time.time()) if ts is None else ts)
    sig = "v0=" + hmac.new(secret.encode(), ("v0:%s:%s" % (ts, body)).encode(), hashlib.sha256).hexdigest()
    return {"X-Slack-Request-Timestamp": ts, "X-Slack-Signature": sig,
            "Content-Type": "application/x-www-form-urlencoded"}


def slack_body(value, callback):
    payload = {"callback_id": callback, "actions": [{"name": "decision", "value": value}]}
    return "payload=" + urllib.parse.quote(json.dumps(payload))


def wait_until_second(sec):
    now = time.time()
    target = (now // 60) * 60 + sec
    if target <= now + 2:
        target += 60
    time.sleep(target - now + 5)


def main():
    global TODAY
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--raw", required=True)
    a = ap.parse_args()
    try:
        from zoneinfo import ZoneInfo
        TODAY = dt.datetime.now(ZoneInfo("Europe/Amsterdam")).date()
    except Exception:  # noqa: BLE001
        pass

    http = Http(a.base, a.raw)
    http.login("admin", "admin.user@lunatech.nl")
    http.login("normal", "normal.user@lunatech.nl")
    R = Recorder(http, a.out, a.raw)
    prev_month_day = (TODAY.replace(day=1) - dt.timedelta(days=1)).replace(day=10)

    # ---- A-01 health, A-19 SPA
    R.case("A-01", "health", "GET", "/health-check")

    # ---- A-03 /me: provisioning
    R.case("A-03", "me-no-token", "GET", "/me")
    _, me_n = R.case("A-03", "me-normal-first-login", "GET", "/me", "normal")
    L.add(me_n["uuid"], "user:normal")
    _, me_a = R.case("A-03", "me-admin-first-login", "GET", "/me", "admin")
    L.add(me_a["uuid"], "user:admin")
    R.case("A-03", "me-normal-again", "GET", "/me", "normal")
    try:
        http.login("unverified", "unverified.user@lunatech.nl")
        R.case("A-03", "me-unverified-email", "GET", "/me", "unverified")
    except urllib.error.HTTPError as e:
        R.observe("A-03", "unverified-user-cannot-get-token", {"actor": "unverified", "note": "password grant at the dev realm"},
                  {"keycloakStatus": e.code, "note": "no token, so the API is never reached"})
    for path in ("/offices", "/schedulesWithMenusInfo", "/users", "/reports?year=2026&month=1"):
        R.case("A-03", "anonymous-" + path.strip("/").split("?")[0], "GET", path)
    R.case("A-03", "anonymous-put-attendance", "PUT", "/attendances/" + str(uuidlib.uuid4()), None, {"isAttending": True})

    # ---- A-04 offices
    R.case("A-04", "post-office-as-normal-forbidden", "POST", "/offices", "normal", {"city": "Rotterdam", "country": "Netherlands"})
    R.case("A-04", "post-office-rotterdam", "POST", "/offices", "admin", {"city": "Rotterdam", "country": "Netherlands"})
    R.case("A-04", "post-office-amsterdam", "POST", "/offices", "admin", {"city": "Amsterdam", "country": "Netherlands"})
    R.case("A-04", "post-office-invalid-body", "POST", "/offices", "admin", {"city": "Paris"})
    offices = json.loads(http.call("GET", "/offices", "admin")[2])
    rtm = find(offices, city="Rotterdam")["uuid"]
    ams = find(offices, city="Amsterdam")["uuid"]
    L.add(rtm, "office:Rotterdam")
    L.add(ams, "office:Amsterdam")
    R.case("A-04", "list-offices-as-normal", "GET", "/offices", "normal")
    R.case("A-04", "get-office", "GET", "/offices/" + rtm, "admin")
    R.case("A-04", "get-office-invalid-uuid", "GET", "/offices/not-a-uuid", "admin")
    R.case("A-04", "get-office-unknown", "GET", "/offices/" + str(uuidlib.uuid4()), "admin")
    R.case("A-04", "put-office", "PUT", "/offices/" + ams, "admin", {"city": "Amsterdam", "country": "NL"})

    # ---- A-05 dishes
    R.case("A-05", "post-dish-soup", "POST", "/dishes", "admin", {"name": "Tomato soup", "description": "With basil", "isVegetarian": True, "isGlutenFree": True})
    R.case("A-05", "post-dish-bread", "POST", "/dishes", "admin", {"name": "Bread", "description": "Sourdough", "isVegetarian": True, "isLactoseFree": True})
    R.case("A-05", "post-dish-fish", "POST", "/dishes", "admin", {"name": "Fish", "description": "Grilled", "hasSeafood": True})
    dishes = json.loads(http.call("GET", "/dishes", "admin")[2])
    soup, bread, fish = (find(dishes, name=n)["uuid"] for n in ("Tomato soup", "Bread", "Fish"))
    for u, n in ((soup, "Tomato soup"), (bread, "Bread"), (fish, "Fish")):
        L.add(u, "dish:" + n)
    R.case("A-05", "list-dishes", "GET", "/dishes", "normal")
    R.case("A-05", "put-dish-partial-resets-flags", "PUT", "/dishes/" + bread, "admin", {"name": "Bread"})
    R.case("A-05", "get-dish-after-partial-put", "GET", "/dishes/" + bread, "admin")

    # ---- A-06 / A-07 menus
    R.case("A-06", "post-menu-a", "POST", "/menus", "admin", {"name": "Menu A", "dishesUuids": [soup, bread]})
    R.case("A-06", "post-menu-b", "POST", "/menus", "admin", {"name": "Menu B", "dishesUuids": [fish]})
    R.case("A-06", "post-menu-empty", "POST", "/menus", "admin", {"name": "Menu Empty", "dishesUuids": []})
    menus = json.loads(http.call("GET", "/menus", "admin")[2])
    ma, mb, me_ = (find(menus, name=n)["uuid"] for n in ("Menu A", "Menu B", "Menu Empty"))
    for u, n in ((ma, "Menu A"), (mb, "Menu B"), (me_, "Menu Empty")):
        L.add(u, "menu:" + n)
    R.case("A-06", "list-menus", "GET", "/menus", "admin")
    R.case("A-06", "put-menu-b-replace-dishes", "PUT", "/menus/" + mb, "admin", {"name": "Menu B", "dishesUuids": [fish, soup]})
    R.case("A-06", "get-menu-b", "GET", "/menus/" + mb, "admin")
    R.case("A-07", "list-menus-with-dishes", "GET", "/menusWithDishesInfo", "normal")
    R.case("A-07", "get-menu-with-dishes", "GET", "/menusWithDishesInfo/" + mb, "normal")
    R.case("A-07", "get-menu-with-dishes-invalid-uuid", "GET", "/menusWithDishesInfo/nope", "normal")

    # ---- A-08 schedules
    plan = [("S1", rtm, ma, d(1)), ("S2", rtm, mb, d(1)), ("S3", ams, ma, d(2)),
            ("S4", rtm, ma, prev_month_day), ("S5", rtm, mb, d(9))]
    R.case("A-08", "post-schedule-as-normal-forbidden", "POST", "/schedules", "normal", {"menuUuid": ma, "officeUuid": rtm, "date": d(1).isoformat()})
    for name, off, menu, day in plan:
        R.case("A-08", "post-schedule-" + name, "POST", "/schedules", "admin", {"menuUuid": menu, "officeUuid": off, "date": day.isoformat()})
    scheds = json.loads(http.call("GET", "/schedules", "admin")[2])
    S = {}
    for name, off, menu, day in plan:
        s = find(scheds, officeUuid=off, menuUuid=menu, date=[day.year, day.month, day.day])
        S[name] = s["uuid"]
        L.add(s["uuid"], "schedule:" + name)
    R.case("A-08", "list-schedules", "GET", "/schedules", "normal")
    R.case("A-08", "get-schedule", "GET", "/schedules/" + S["S3"], "admin")
    R.case("A-08", "put-schedule-move-date", "PUT", "/schedules/" + S["S3"], "admin", {"menuUuid": ma, "officeUuid": ams, "date": d(3).isoformat()})

    # ---- A-09 schedules with menus
    R.case("A-09", "list-from-today", "GET", "/schedulesWithMenusInfo?fromdate=" + TODAY.isoformat(), "normal")
    R.case("A-09", "list-from-today-rotterdam", "GET", "/schedulesWithMenusInfo?fromdate=%s&office=%s" % (TODAY.isoformat(), rtm), "normal")
    R.case("A-09", "list-all", "GET", "/schedulesWithMenusInfo", "normal")
    R.case("A-09", "get-one", "GET", "/schedulesWithMenusInfo/" + S["S1"], "normal")
    R.case("A-09", "bad-fromdate", "GET", "/schedulesWithMenusInfo?fromdate=14-12-2026", "normal")

    # ---- A-14 attendances of a user, learn attendance ids
    att = {}
    for who in ("normal", "admin"):
        uid = me_n["uuid"] if who == "normal" else me_a["uuid"]
        rows = json.loads(http.call("GET", "/attendancesWithScheduleInfo/" + uid, "admin")[2])
        for r_ in rows:
            sname = L.by_uuid.get(str(r_["scheduleUuid"]).lower(), "?")
            att[(who, sname.split(":")[-1])] = r_["uuid"]
            L.add(r_["uuid"], "attendance:%s:%s" % (who, sname.split(":")[-1]))
    R.case("A-14", "own-from-today", "GET", "/attendancesWithScheduleInfo/%s?fromdate=%s" % (me_n["uuid"], TODAY.isoformat()), "normal")
    R.case("A-14", "own-all", "GET", "/attendancesWithScheduleInfo/" + me_n["uuid"], "normal")
    R.case("A-14", "own-rotterdam", "GET", "/attendancesWithScheduleInfo/%s?office=%s" % (me_n["uuid"], rtm), "normal")
    R.case("A-14", "other-users-as-normal", "GET", "/attendancesWithScheduleInfo/" + me_a["uuid"], "normal")

    # ---- A-13 answer attendances
    R.case("A-13", "normal-yes-S1", "PUT", "/attendances/" + att[("normal", "S1")], "normal", {"isAttending": True})
    R.case("A-13", "normal-no-S2", "PUT", "/attendances/" + att[("normal", "S2")], "normal", {"isAttending": False})
    R.case("A-13", "normal-yes-S4-past", "PUT", "/attendances/" + att[("normal", "S4")], "normal", {"isAttending": True})
    R.case("A-13", "normal-edits-admin-forbidden", "PUT", "/attendances/" + att[("admin", "S1")], "normal", {"isAttending": True})
    R.case("A-13", "admin-edits-normal-S3", "PUT", "/attendances/" + att[("normal", "S3")], "admin", {"isAttending": True})
    R.case("A-13", "admin-yes-S1", "PUT", "/attendances/" + att[("admin", "S1")], "admin", {"isAttending": True})
    R.case("A-13", "admin-yes-S4-past", "PUT", "/attendances/" + att[("admin", "S4")], "admin", {"isAttending": True})
    R.case("A-13", "unknown-attendance", "PUT", "/attendances/" + str(uuidlib.uuid4()), "admin", {"isAttending": True})
    R.case("A-13", "post-attendance-for-other-forbidden", "POST", "/attendances", "normal", {"scheduleUuid": S["S1"], "userUuid": me_a["uuid"], "isAttending": True})

    # ---- A-15 / A-16 guests
    ext = json.loads(http.call("GET", "/externalAttendancesWithScheduleInfo", "admin")[2])
    for e in ext:
        sname = L.by_uuid.get(str(e.get("scheduleUuid", "")).lower(), "?").split(":")[-1]
        L.add(e["uuid"], "external:" + sname)
    ext_by = {L.by_uuid[str(e["uuid"]).lower()].split(":")[-1]: e["uuid"] for e in ext}
    R.case("A-15", "normal-sets-guests-S1", "PUT", "/externalAttendances/" + ext_by["S1"], "normal", {"attendancesCount": 3})
    R.case("A-15", "admin-sets-guests-S4", "PUT", "/externalAttendances/" + ext_by["S4"], "admin", {"attendancesCount": 2})
    R.case("A-15", "admin-sets-guests-S5-nobody-joining", "PUT", "/externalAttendances/" + ext_by["S5"], "admin", {"attendancesCount": 4})
    R.case("A-16", "list-from-today", "GET", "/externalAttendancesWithScheduleInfo?fromdate=" + TODAY.isoformat(), "normal")
    R.case("A-16", "list-all-rotterdam", "GET", "/externalAttendancesWithScheduleInfo?office=" + rtm, "normal")

    # ---- A-10 who is joining
    R.case("A-10", "from-today", "GET", "/schedulesWithAttendanceInfo?fromdate=" + TODAY.isoformat(), "normal")
    R.case("A-10", "all-amsterdam", "GET", "/schedulesWithAttendanceInfo?office=" + ams, "normal")

    # ---- A-17 users
    R.case("A-17", "list-as-normal-forbidden", "GET", "/users", "normal")
    R.case("A-17", "list-as-admin", "GET", "/users", "admin")
    R.case("A-17", "get-own", "GET", "/users/" + me_n["uuid"], "normal")
    R.case("A-17", "get-other-forbidden", "GET", "/users/" + me_a["uuid"], "normal")
    R.case("A-17", "put-own-office-and-optout", "PUT", "/users/" + me_n["uuid"], "normal", {"officeUuid": rtm, "optOutLunches": True})
    R.case("A-17", "get-own-after-optout", "GET", "/users/" + me_n["uuid"], "normal")
    R.case("A-17", "put-own-without-optout-resets", "PUT", "/users/" + me_n["uuid"], "normal", {"officeUuid": rtm})
    R.case("A-17", "get-own-after-reset", "GET", "/users/" + me_n["uuid"], "normal")

    # ---- A-18 reports (F-01 workbook)
    R.case("A-18", "report-as-normal-forbidden", "GET", "/reports?year=%d&month=%d" % (d(1).year, d(1).month), "normal")
    R.case("A-18", "report-month-of-D+1", "GET", "/reports?year=%d&month=%d" % (d(1).year, d(1).month), "admin", xlsx_b64=True)
    R.case("A-18", "report-previous-month", "GET", "/reports?year=%d&month=%d" % (prev_month_day.year, prev_month_day.month), "admin", xlsx_b64=True)
    R.case("A-18", "report-empty-month", "GET", "/reports?year=2023&month=1", "admin", xlsx_b64=True)
    R.case("A-18", "report-missing-params", "GET", "/reports", "admin")

    # ---- A-02 Slack interactions (signed with the test secret)
    b = slack_body(att[("admin", "S3")] + "_true", "Amsterdam_Thursday")
    R.case("A-02", "slack-yes", "POST", "/slack", raw_body=b, headers=slack_headers(b))
    b = slack_body(att[("admin", "S2")] + "_false", "Rotterdam_Tuesday")
    R.case("A-02", "slack-no", "POST", "/slack", raw_body=b, headers=slack_headers(b))
    b = slack_body(att[("admin", "S5")] + "_true", "Rotterdam_Some_Office_Friday")
    R.case("A-02", "slack-yes-underscore-office", "POST", "/slack", raw_body=b, headers=slack_headers(b))
    b = slack_body(att[("admin", "S5")] + "_maybe", "Rotterdam_Friday")
    R.case("A-02", "slack-bad-value", "POST", "/slack", raw_body=b, headers=slack_headers(b))
    b = slack_body(str(uuidlib.uuid4()) + "_true", "Rotterdam_Friday")
    R.case("A-02", "slack-unknown-attendance", "POST", "/slack", raw_body=b, headers=slack_headers(b))
    b = slack_body(att[("admin", "S5")] + "_true", "Rotterdam_Friday")
    R.case("A-02", "slack-bad-signature", "POST", "/slack", raw_body=b, headers=slack_headers(b, secret="wrong"))
    R.case("A-02", "slack-stale-timestamp", "POST", "/slack", raw_body=b, headers=slack_headers(b, ts=int(time.time()) - 600))
    R.case("A-02", "slack-no-payload", "POST", "/slack", raw_body="foo=bar", headers=slack_headers("foo=bar"))
    R.case("A-14", "admin-after-slack", "GET", "/attendancesWithScheduleInfo/" + me_a["uuid"], "admin")

    # ---- A-11 / A-12 recurrent schedules (created late: the job fires every minute)
    R.case("A-11", "post-rec-R1-due", "POST", "/recurrentschedules", "admin", {"menuUuid": ma, "officeUuid": rtm, "repetitionDays": 7, "nextDate": d(4).isoformat()})
    R.case("A-11", "post-rec-R2-today", "POST", "/recurrentschedules", "admin", {"menuUuid": mb, "officeUuid": rtm, "repetitionDays": 14, "nextDate": TODAY.isoformat()})
    R.case("A-11", "post-rec-R3-later", "POST", "/recurrentschedules", "admin", {"menuUuid": ma, "officeUuid": ams, "repetitionDays": 28, "nextDate": d(20).isoformat()})
    R.case("A-06", "post-menu-c", "POST", "/menus", "admin", {"name": "Menu C", "dishesUuids": [bread]})
    mc = find(json.loads(http.call("GET", "/menus", "admin")[2]), name="Menu C")["uuid"]
    L.add(mc, "menu:Menu C")
    R.case("A-11", "post-rec-R4-menu-c", "POST", "/recurrentschedules", "admin", {"menuUuid": mc, "officeUuid": rtm, "repetitionDays": 7, "nextDate": d(5).isoformat()})
    R.case("A-06", "delete-menu-c-before-job", "DELETE", "/menus/" + mc, "admin")
    recs = json.loads(http.call("GET", "/recurrentschedules", "admin")[2])
    RS = {}
    for name, day in (("R1", d(4)), ("R2", TODAY), ("R3", d(20)), ("R4", d(5))):
        r_ = [x for x in recs if x["nextDate"] == [day.year, day.month, day.day]]
        if r_:
            RS[name] = r_[0]["uuid"]
            L.add(r_[0]["uuid"], "recurrent:" + name)
    setup_done = time.time()

    # ---- B-01 recurrent job: wait for a run after setup (cron second 30)
    wait_until_second(30)
    R.case("B-01", "schedules-after-job", "GET", "/schedulesWithMenusInfo?fromdate=" + TODAY.isoformat(), "admin")
    for x in json.loads(http.call("GET", "/schedules", "admin")[2]):
        if x["date"] == [d(4).year, d(4).month, d(4).day] and x["menuUuid"] == ma:
            L.add(x["uuid"], "schedule:from-R1")
        if x["date"] == [d(5).year, d(5).month, d(5).day] and x["menuUuid"] == mc:
            L.add(x["uuid"], "schedule:from-R4")
    R.case("B-01", "all-schedules-after-job", "GET", "/schedules", "admin")
    R.case("B-01", "recurrent-after-job", "GET", "/recurrentSchedulesWithMenusInfo", "admin")
    R.case("A-12", "list-rotterdam", "GET", "/recurrentSchedulesWithMenusInfo?office=" + rtm, "normal")
    if "R3" in RS:
        R.case("A-12", "get-R3", "GET", "/recurrentSchedulesWithMenusInfo/" + RS["R3"], "normal")
        R.case("A-11", "put-R3", "PUT", "/recurrentschedules/" + RS["R3"], "admin", {"menuUuid": ma, "officeUuid": ams, "repetitionDays": 21, "nextDate": d(20).isoformat()})
        R.case("A-11", "get-R3", "GET", "/recurrentschedules/" + RS["R3"], "admin")

    # ---- B-02 / E-01 monthly email via the local SMTP sink (cron second 45)
    wait_until_second(45)
    msgs = json.load(urllib.request.urlopen(MAILPIT + "/messages"))["messages"]
    fresh = [m for m in msgs if dt.datetime.fromisoformat(m["Created"].replace("Z", "+00:00")).timestamp() > setup_done]
    if fresh:
        mid = fresh[0]["ID"]
        full = json.load(urllib.request.urlopen(MAILPIT + "/message/" + mid))
        attach = []
        for p in full.get("Attachments", []):
            blob = urllib.request.urlopen("%s/message/%s/part/%s" % (MAILPIT, mid, p["PartID"])).read()
            attach.append({"fileName": p["FileName"], "contentType": p["ContentType"], "workbook": dump_xlsx(blob)})
        R.observe("E-01", "monthly-report-email",
                  {"trigger": "B-02 cron, report for the month before the capture day"},
                  {"from": full["From"]["Address"], "to": [t["Address"] for t in full["To"]],
                   "subject": full["Subject"], "text": full["Text"].strip(), "attachments": attach})
    else:
        R.observe("E-01", "monthly-report-email-MISSING", {}, {"error": "no email reached the SMTP sink"})

    # ---- deletes and cascades (after the jobs, so the job outputs are stable)
    R.case("A-05", "delete-dish-fish", "DELETE", "/dishes/" + fish, "admin")
    R.case("A-07", "menu-b-after-dish-delete", "GET", "/menusWithDishesInfo/" + mb, "admin")
    R.case("A-06", "delete-menu-b", "DELETE", "/menus/" + mb, "admin")
    R.case("A-04", "delete-office-amsterdam", "DELETE", "/offices/" + ams, "admin")
    R.case("A-04", "get-deleted-office", "GET", "/offices/" + ams, "admin")
    R.case("A-08", "delete-schedule-S1", "DELETE", "/schedules/" + S["S1"], "admin")
    if "R3" in RS:
        R.case("A-11", "delete-R3", "DELETE", "/recurrentschedules/" + RS["R3"], "admin")
    R.case("A-08", "schedules-after-deletes", "GET", "/schedules", "admin")
    R.case("A-10", "who-is-joining-after-deletes", "GET", "/schedulesWithAttendanceInfo", "admin")
    R.case("A-17", "delete-normal-user", "DELETE", "/users/" + me_n["uuid"], "admin")
    R.case("A-17", "list-after-delete", "GET", "/users", "admin")
    R.case("A-03", "me-deleted-user", "GET", "/me", "normal")
    R.case("A-18", "report-previous-month-after-user-delete", "GET", "/reports?year=%d&month=%d" % (prev_month_day.year, prev_month_day.month), "admin", xlsx_b64=True)
    R.case("A-13", "post-duplicate-attendance", "POST", "/attendances", "admin", {"scheduleUuid": S["S4"], "userUuid": me_a["uuid"], "isAttending": True})
    R.case("A-14", "admin-after-duplicate", "GET", "/attendancesWithScheduleInfo/" + me_a["uuid"], "admin")
    R.case("A-18", "report-previous-month-after-duplicate", "GET", "/reports?year=%d&month=%d" % (prev_month_day.year, prev_month_day.month), "admin", xlsx_b64=True)

    # ---- CORS (added 2026-12-14, ADR-002 amendment 2). Appended at the end so earlier step numbers do not move.
    origin = "http://localhost:3000"
    R.cors_case("CORS", "preflight-put-allowed", "OPTIONS", "/offices",
                {"Origin": origin, "Access-Control-Request-Method": "PUT", "Access-Control-Request-Headers": "authorization,content-type"})
    R.cors_case("CORS", "preflight-delete-allowed", "OPTIONS", "/offices",
                {"Origin": origin, "Access-Control-Request-Method": "DELETE"})
    R.cors_case("CORS", "preflight-patch-refused", "OPTIONS", "/offices",
                {"Origin": origin, "Access-Control-Request-Method": "PATCH"})
    R.cors_case("CORS", "preflight-header-refused", "OPTIONS", "/offices",
                {"Origin": origin, "Access-Control-Request-Method": "GET", "Access-Control-Request-Headers": "x-custom"})
    R.cors_case("CORS", "get-health-with-origin", "GET", "/health-check", {"Origin": origin})
    R.cors_case("CORS", "get-offices-with-origin-no-token", "GET", "/offices", {"Origin": origin})
    R.cors_case("CORS", "patch-offices-with-origin", "PATCH", "/offices", {"Origin": origin})
    R.cors_case("CORS", "get-health-no-origin", "GET", "/health-check", {})

    # ---- DECODE (added 2026-12-15 for U-00d): how the legacy reads request input end to end.
    # Appended at the end so earlier step numbers do not move. Rotterdam is restored after the
    # body cases. Expected texts of framework 400s are masked by parity.md; statuses are not.
    J = {"Content-Type": "application/json"}
    good = b'{"city":"Rotterdam","country":"Netherlands"}'
    office = "/offices/" + rtm
    R.raw_case("DECODE", "body-json", "PUT", office, "admin", J, good)
    R.raw_case("DECODE", "body-no-content-type", "PUT", office, "admin", {}, good)
    R.raw_case("DECODE", "body-text-plain", "PUT", office, "admin", {"Content-Type": "text/plain"}, good)
    R.raw_case("DECODE", "body-json-utf8-charset", "PUT", office, "admin", {"Content-Type": "application/json; charset=UTF-8"}, good)
    R.raw_case("DECODE", "body-json-upper-case-type", "PUT", office, "admin", {"Content-Type": "APPLICATION/JSON"}, good)
    R.raw_case("DECODE", "body-vnd-json", "PUT", office, "admin", {"Content-Type": "application/vnd.api+json"}, good)
    R.raw_case("DECODE", "body-malformed-content-type", "PUT", office, "admin", {"Content-Type": "application/"}, good)
    R.raw_case("DECODE", "body-empty", "PUT", office, "admin", J, b"")
    R.raw_case("DECODE", "body-null", "PUT", office, "admin", J, b"null")
    R.raw_case("DECODE", "body-array", "PUT", office, "admin", J, b"[]")
    R.raw_case("DECODE", "body-unknown-field", "PUT", office, "admin", J, b'{"city":"Rotterdam","country":"Netherlands","x":1}')
    R.raw_case("DECODE", "body-trailing-token", "PUT", office, "admin", J, good + b" trailing")
    R.raw_case("DECODE", "body-latin1-charset", "PUT", office, "admin", {"Content-Type": "application/json; charset=ISO-8859-1"}, '{"city":"Rötterdam","country":"Netherlands"}'.encode("latin-1"))
    R.raw_case("DECODE", "read-back-latin1", "GET", office, "admin")
    R.raw_case("DECODE", "body-utf8-bytes-latin1-charset", "PUT", office, "admin", {"Content-Type": "application/json; charset=ISO-8859-1"}, '{"city":"Rötterdam","country":"Netherlands"}'.encode("utf-8"))
    R.raw_case("DECODE", "read-back-utf8-as-latin1", "GET", office, "admin")
    R.raw_case("DECODE", "restore-rotterdam", "PUT", office, "admin", J, good)
    # Query parameters (Netty QueryStringDecoder, Ktor call.parameters)
    sw = "/schedulesWithMenusInfo"
    today = TODAY.isoformat()
    R.raw_case("DECODE", "query-baseline", "GET", sw + "?fromdate=" + today, "normal")
    R.raw_case("DECODE", "query-name-case-insensitive", "GET", sw + "?FROMDATE=" + today, "normal")
    R.raw_case("DECODE", "query-empty-value", "GET", sw + "?fromdate=", "normal")
    R.raw_case("DECODE", "query-no-equals", "GET", sw + "?fromdate", "normal")
    R.raw_case("DECODE", "query-first-value-wins", "GET", sw + "?fromdate=" + today + "&fromdate=2020-01-01", "normal")
    R.raw_case("DECODE", "query-bad-percent", "GET", sw + "?fromdate=%zz", "normal")
    R.raw_case("DECODE", "query-semicolon-literal", "GET", sw + "?office=" + rtm + ";x=1", "normal")
    R.raw_case("DECODE", "query-plus-is-space", "GET", sw + "?office=+" + rtm, "normal")
    R.raw_case("DECODE", "query-percent-encoded-value", "GET", sw + "?fromdate=" + today + "&office=" + urllib.parse.quote(rtm, safe=""), "normal")
    R.raw_case("DECODE", "query-unknown-param-ignored", "GET", sw + "?fromdate=" + today + "&zzz=1", "normal")
    # Path versus query parameters (query first, path only if missing)
    R.raw_case("DECODE", "path-overridden-by-query", "GET", "/offices/" + rtm + "?uuid=" + ams, "admin")
    R.raw_case("DECODE", "path-invalid-query-valid", "GET", "/offices/not-a-uuid?uuid=" + rtm, "admin")
    R.raw_case("DECODE", "path-percent-encoded-uuid", "GET", "/offices/" + rtm.replace("-", "%2D"), "admin",
               record_path="/offices/" + rtm, note="send the UUID with every '-' percent-encoded as %2D")
    # Kotlin String.toInt on query values (/reports)
    R.raw_case("DECODE", "toint-plus-sign", "GET", "/reports?year=%2B2023&month=1", "admin")
    R.raw_case("DECODE", "toint-not-a-number", "GET", "/reports?year=x&month=1", "admin")
    R.raw_case("DECODE", "toint-space", "GET", "/reports?year=2023&month=+1", "admin")
    R.raw_case("DECODE", "toint-month-13", "GET", "/reports?year=2023&month=13", "admin")
    R.raw_case("DECODE", "toint-first-value-wins", "GET", "/reports?year=2023&month=1&month=13", "admin")
    # Added later the same day (2026-12-15): lazy query decoding and Content-Type parsing.
    R.raw_case("DECODE", "query-bad-percent-on-route-without-params", "GET", "/offices?a=%zz", "admin")
    R.raw_case("DECODE", "content-type-list-last-wins", "PUT", office, "admin", {"Content-Type": "text/plain, application/json"}, good)
    R.raw_case("DECODE", "content-type-list-json-first", "PUT", office, "admin", {"Content-Type": "application/json, text/plain"}, good)
    R.raw_case("DECODE", "content-type-quoted-charset", "PUT", office, "admin", {"Content-Type": 'application/json; charset="UTF-8"'}, good)
    R.raw_case("DECODE", "query-bad-percent-anonymous", "GET", "/offices?a=%zz", None)
    R.raw_case("DECODE", "query-bad-percent-health", "GET", "/health-check?a=%zz", None)
    R.raw_case("DECODE", "query-bad-percent-spa-root", "GET", "/?a=%zz", None)
    # Reach of the bad-% 400: only routed calls read the query (review of U-00d1)
    R.raw_case("DECODE", "query-bad-percent-post-unrouted", "POST", "/nope?a=%zz", None)
    R.raw_case("DECODE", "query-bad-percent-get-unknown-path", "GET", "/nope/deep?a=%zz", None)
    R.raw_case("DECODE", "query-bad-percent-wrong-method", "PATCH", "/offices?a=%zz", "admin")
    R.raw_case("DECODE", "query-bad-percent-delete-root", "DELETE", "/?a=%zz", None)
    R.raw_case("DECODE", "query-bad-percent-post-guarded-anonymous", "POST", "/offices?a=%zz", None)
    # Parameter names compared by Ktor's case-insensitive map: dotless i, dotted capital I
    R.raw_case("DECODE", "query-name-dotless-i", "GET", "/offices/" + rtm + "?uu%C4%B1d=" + ams, "admin")
    R.raw_case("DECODE", "query-name-dotted-capital-i", "GET", "/offices/" + rtm + "?uu%C4%B0d=" + ams, "admin")
    # A bad % in the path; HEAD; the 405's Allow header (second review of U-00d1)
    K = ("Allow",)
    R.raw_case("DECODE", "path-bad-percent-unknown-get", "GET", "/nope/%zz", None, keep_headers=K)
    R.raw_case("DECODE", "path-bad-percent-unknown-post", "POST", "/nope/%zz", None, keep_headers=K)
    R.raw_case("DECODE", "path-bad-percent-office", "GET", "/offices/%zz", "admin", keep_headers=K)
    R.raw_case("DECODE", "path-truncated-percent", "GET", "/nope/%2", None, keep_headers=K)
    R.raw_case("DECODE", "path-percent-invalid-utf8-office", "GET", "/offices/%FF", "admin", keep_headers=K)
    R.raw_case("DECODE", "head-root", "HEAD", "/", None, keep_headers=K)
    R.raw_case("DECODE", "head-root-bad-query", "HEAD", "/?a=%zz", None, keep_headers=K)
    R.raw_case("DECODE", "head-spa-path", "HEAD", "/nope/deep", None, keep_headers=K)
    R.raw_case("DECODE", "head-spa-path-bad-query", "HEAD", "/nope/deep?a=%zz", None, keep_headers=K)
    R.raw_case("DECODE", "head-health", "HEAD", "/health-check", None, keep_headers=K)
    R.raw_case("DECODE", "head-health-bad-query", "HEAD", "/health-check?a=%zz", None, keep_headers=K)
    R.raw_case("DECODE", "head-api", "HEAD", "/offices", "admin", keep_headers=K)
    R.raw_case("DECODE", "head-api-bad-query", "HEAD", "/offices?a=%zz", "admin", keep_headers=K)
    R.raw_case("DECODE", "wrong-method-allow-header", "PATCH", "/offices", "admin", keep_headers=K)
    # CORS headers on the routing edge's answers (break-it check of U-00d1)
    o = {"Origin": "http://localhost:3000"}
    KC = ("Allow", "Access-Control-Allow-Origin", "Vary")
    R.raw_case("DECODE", "path-bad-percent-with-origin", "GET", "/nope/%zz", None, o, keep_headers=KC)
    R.raw_case("DECODE", "head-with-origin", "HEAD", "/offices", "admin", o, keep_headers=KC)
    R.raw_case("DECODE", "query-bad-percent-with-origin", "GET", "/offices?a=%zz", "admin", o, keep_headers=KC)
    # Empty path segments and trailing slashes (third review of U-00d1)
    R.raw_case("DECODE", "empty-segment-health", "GET", "//health-check", None, keep_headers=K)
    R.raw_case("DECODE", "empty-segment-offices-list", "GET", "//offices", "admin", keep_headers=K)
    R.raw_case("DECODE", "empty-segment-office", "GET", "/offices//" + rtm, "admin", keep_headers=K)
    R.raw_case("DECODE", "trailing-slash-office", "GET", "/offices/" + rtm + "/", "admin", keep_headers=K)
    R.raw_case("DECODE", "trailing-slash-health", "GET", "/health-check/", None, keep_headers=K)
    R.raw_case("DECODE", "empty-segment-post-anonymous", "POST", "//offices", None, keep_headers=K)
    R.raw_case("DECODE", "empty-segment-and-trailing-slash", "GET", "/offices//" + rtm + "/", "admin", keep_headers=K)

    R.flush()
    meta = {"captured_on": TODAY.isoformat(), "legacy_baseline": "aa5c15a",
            "jvm": "-Duser.timezone=Europe/Amsterdam -Duser.language=en -Duser.country=NL",
            "steps": [{"step": s, "interface": i, "file": f} for s, i, f in R.index]}
    Path(a.out, "capture", "last-capture.json").write_text(json.dumps(meta, indent=2) + "\n")
    print("captured %d steps on %s" % (R.step, TODAY))


if __name__ == "__main__":
    sys.exit(main())
