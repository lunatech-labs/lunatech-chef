#!/usr/bin/env python3
"""Golden dataset capture for Lunatech Chef (legacy), step 1 of the modernisation.

Replays fixed scenarios against a LOCAL legacy instance and writes, per interface,
`inputs/<case>.json` (the request) and `expected/<case>.json` (the normalised response),
plus database snapshots for side effects.

Never point this at production. It refuses any base URL that is not localhost.

Usage (normally called by run_capture.sh):
    python3 -I capture.py api    # phase 1: HTTP interfaces, app started with jobs disabled
    python3 -I capture.py jobs   # phase 2: B-01 and B-02, app started with jobs at a fixed minute
    python3 -I capture.py slack-setup / slack-runs   # B-03 against a TEST Slack workspace (run_slack.sh)

Standard library only.
"""

import base64
import datetime as dt
import hashlib
import hmac
import json
import os
import re
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
import zipfile
import io

HERE = os.path.dirname(os.path.abspath(__file__))
GOLDEN = os.path.dirname(HERE)
STATE_FILE = os.path.join(HERE, "out", "state.json")

APP = os.environ.get("GOLDEN_APP_URL", "http://localhost:8090")
KC = os.environ.get("GOLDEN_KEYCLOAK_URL", "http://localhost:8081/realms/lunatech")
MAILPIT = os.environ.get("GOLDEN_MAILPIT_URL", "http://localhost:8025")
DB = os.environ.get("GOLDEN_DB", "lunatech-chef-golden")
SLACK_SECRET = os.environ.get("SLACK_SIGNING_SECRET", "golden-local-signing-secret")
# Local Keycloak fixture users from dockerdev/keycloak/lunatech-realm.json (not real people).
FIXTURE_PASSWORD = os.environ.get("GOLDEN_FIXTURE_PASSWORD", "lunachef")
USERS = {
    "admin": "admin.user@lunatech.nl",
    "normal": "normal.user@lunatech.nl",
    "unverified": "unverified.user@lunatech.nl",
}

for url in (APP, KC, MAILPIT):
    host = urllib.parse.urlparse(url).hostname
    if host not in ("localhost", "127.0.0.1"):
        sys.exit(f"Refusing to run against non-local host: {url}")

TODAY = dt.date.today()

# ---------------------------------------------------------------- normalisation

UUID_RE = re.compile(r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}", re.I)
ISO_DATE_RE = re.compile(r"\b(\d{4})-(\d{2})-(\d{2})\b")
ZERO_UUID = "00000000-0000-0000-0000-000000000000"


def load_state():
    if os.path.exists(STATE_FILE):
        with open(STATE_FILE) as f:
            return json.load(f)
    return {"uuids": {}, "ids": {}}


STATE = load_state()


def save_state():
    os.makedirs(os.path.dirname(STATE_FILE), exist_ok=True)
    with open(STATE_FILE, "w") as f:
        json.dump(STATE, f, indent=2, sort_keys=True)


def uuid_label(u):
    u = u.lower()
    if u == ZERO_UUID:
        return "<uuid-zero>"
    m = STATE["uuids"]
    if u not in m:
        m[u] = f"<uuid-{len(m) + 1}>"
    return m[u]


def rel_date(d):
    n = (d - TODAY).days
    return "D" if n == 0 else f"D{n:+d}"


SLACK_TEST_EMAIL = os.environ.get("SLACK_TEST_EMAIL", "").strip()
REPO_ROOT = subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True,
                           cwd=os.path.dirname(os.path.abspath(__file__))).stdout.strip()


def norm_str(s):
    if REPO_ROOT:  # the local checkout path holds the OS user name (A-01)
        s = s.replace(REPO_ROOT, "<repo>")
    if SLACK_TEST_EMAIL:  # the test-workspace member's real address never lands in golden data
        s = re.sub(re.escape(SLACK_TEST_EMAIL), "slack-member@example.test", s, flags=re.I)
    s = UUID_RE.sub(lambda m: uuid_label(m.group(0)), s)

    def iso(m):
        try:
            return rel_date(dt.date(int(m.group(1)), int(m.group(2)), int(m.group(3))))
        except ValueError:
            return m.group(0)

    return ISO_DATE_RE.sub(iso, s)


def is_date_array(v):
    return (
        isinstance(v, list) and len(v) == 3 and all(isinstance(x, int) for x in v)
        and 2000 <= v[0] <= 2100 and 1 <= v[1] <= 12 and 1 <= v[2] <= 31
    )


def norm(v):
    """Mask what the parity table will mask: UUIDs (stable labels) and dates (relative to capture day).
    Keeps the shape: a date sent as [y,m,d] stays a list, so the wire format is still visible."""
    if is_date_array(v):
        return ["date-array", rel_date(dt.date(*v))]
    if isinstance(v, dict):
        return {k: norm(x) for k, x in v.items()}
    if isinstance(v, list):
        return [norm(x) for x in v]
    if isinstance(v, str):
        return norm_str(v)
    return v


# ---------------------------------------------------------------- http

TOKENS = {}


def token(who):
    if who not in TOKENS:
        data = urllib.parse.urlencode({
            "grant_type": "password", "client_id": "lunachef",
            "username": USERS[who], "password": FIXTURE_PASSWORD, "scope": "openid email profile",
        }).encode()
        with urllib.request.urlopen(urllib.request.Request(f"{KC}/protocol/openid-connect/token", data=data)) as r:
            TOKENS[who] = json.load(r)["access_token"]
    return TOKENS[who]


def http(method, path, who=None, body=None, query=None, headers=None, raw=None):
    url = APP + path + ("?" + urllib.parse.urlencode(query) if query else "")
    h = dict(headers or {})
    data = raw
    if body is not None:
        data = json.dumps(body).encode()
        h["Content-Type"] = "application/json"
    if who:
        h["Authorization"] = "Bearer " + token(who)
    req = urllib.request.Request(url, data=data, method=method, headers=h)
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            return r.status, dict(r.headers), r.read()
    except urllib.error.HTTPError as e:
        return e.code, dict(e.headers), e.read()


def parse_body(raw, ctype):
    text = raw.decode("utf-8", errors="replace")
    if "json" in (ctype or "") or text[:1] in "[{":
        try:
            return json.loads(text)
        except ValueError:
            pass
    return text


VOLATILE_HEADERS = {"date", "content-length", "connection", "transfer-encoding", "server"}  # parity.md, 2026-12-01 and 2026-12-03


def kept_headers(h):
    return {k: v for k, v in h.items() if k.lower() not in VOLATILE_HEADERS}


def write_case(iface, case, request, response):
    for sub, payload in (("inputs", request), ("expected", response)):
        d = os.path.join(GOLDEN, iface, sub)
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, f"{case}.json"), "w") as f:
            json.dump(norm(payload), f, indent=2, sort_keys=True, ensure_ascii=False)
            f.write("\n")


def case(iface, name, method, path, who=None, body=None, query=None, headers=None, raw=None, note=None):
    status, rh, rb = http(method, path, who, body, query, headers, raw)
    ctype = rh.get("Content-Type", "")
    parsed = parse_body(rb, ctype)
    request = {"method": method, "path": path, "query": query, "as": who, "body": body,
               "rawBody": raw.decode() if raw else None, "headers": headers, "note": note}
    response = {"status": status, "headers": kept_headers(rh),
                "body": parsed}
    write_case(iface, name, request, response)
    print(f"  {iface:5} {name:40} {status}")
    return status, parsed


# ---------------------------------------------------------------- database snapshots

# Rows sorted by business keys (parity.md: "row order ... sorted by business keys"), never by random UUIDs
TABLES = {
    "offices": "select t.* from offices t order by t.city, t.country, t.is_deleted, t.ctid",
    "dishes": "select t.* from dishes t order by t.name, t.is_deleted, t.ctid",
    "menus": "select t.* from menus t order by t.name, t.is_deleted, t.ctid",
    "dishes_on_menus": "select t.* from dishes_on_menus t left join menus m on m.uuid = t.menu_uuid "
                       "left join dishes d on d.uuid = t.dish_uuid order by m.name, d.name, t.ctid",
    "schedules": "select t.* from schedules t left join offices o on o.uuid = t.office_uuid "
                 "left join menus m on m.uuid = t.menu_uuid order by t.date, o.city, m.name, t.is_deleted, t.ctid",
    "recurrent_schedules": "select t.* from recurrent_schedules t left join offices o on o.uuid = t.office_uuid "
                           "left join menus m on m.uuid = t.menu_uuid "
                           "order by t.next_date, o.city, m.name, t.repetition_days, t.is_deleted, t.ctid",
    "users": "select t.* from users t order by {email:t.email_address}, t.is_deleted, t.ctid",
    "attendances": "select t.* from attendances t left join schedules s on s.uuid = t.schedule_uuid "
                   "left join offices o on o.uuid = s.office_uuid left join menus m on m.uuid = s.menu_uuid "
                   "left join users u on u.uuid = t.user_uuid "
                   "order by s.date, o.city, m.name, {email:u.email_address}, t.is_attending nulls first, t.is_deleted, t.ctid",
    "external_attendances": "select t.* from external_attendances t left join schedules s on s.uuid = t.schedule_uuid "
                            "left join offices o on o.uuid = s.office_uuid left join menus m on m.uuid = s.menu_uuid "
                            "order by s.date, o.city, m.name, t.attendances_count, t.is_deleted, t.ctid",
}


def table_sql(t):
    """Sort on the email as it will appear after masking, so the row order never depends on the tester's address."""
    def email(m):
        col = m.group(1)
        if not SLACK_TEST_EMAIL:
            return col
        return f"(case when lower({col}) = lower({sql_str(SLACK_TEST_EMAIL)}) then 'slack-member@example.test' else {col} end)"
    return re.sub(r"\{email:([\w.]+)\}", email, TABLES[t])


def psql_json(sql):
    out = subprocess.run(
        ["docker", "compose", "exec", "-T", "postgres", "psql", "-U", "postgres", "-d", DB, "-At", "-c", sql],
        check=True, capture_output=True, text=True, cwd=repo_root(),
    ).stdout.strip()
    return json.loads(out) if out else []


def repo_root():
    return subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True,
                          cwd=HERE).stdout.strip()


def snapshot(iface, name, tables=None):
    snap = {}
    for t in tables or TABLES:
        snap[t] = psql_json(f"select coalesce(json_agg(x), '[]') from ({table_sql(t)}) x") or []
    d = os.path.join(GOLDEN, iface, "expected")
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, f"{name}.db.json"), "w") as f:
        json.dump(norm(snap), f, indent=2, sort_keys=True, ensure_ascii=False)
        f.write("\n")
    print(f"  {iface:5} {name + '.db':40} snapshot")


# ---------------------------------------------------------------- xlsx

NS = {"m": "http://schemas.openxmlformats.org/spreadsheetml/2006/main",
      "r": "http://schemas.openxmlformats.org/officeDocument/2006/relationships"}


def xlsx_to_json(data):
    z = zipfile.ZipFile(io.BytesIO(data))
    shared = []
    if "xl/sharedStrings.xml" in z.namelist():
        for si in ET.fromstring(z.read("xl/sharedStrings.xml")).findall("m:si", NS):
            shared.append("".join(t.text or "" for t in si.iter(f"{{{NS['m']}}}t")))
    bold_xf = set()  # cell style indexes whose font is bold (parity.md: bold header cells)
    if "xl/styles.xml" in z.namelist():
        st = ET.fromstring(z.read("xl/styles.xml"))
        fonts = st.find("m:fonts", NS)
        bold_fonts = {i for i, f in enumerate(fonts if fonts is not None else [])
                      if f.find("m:b", NS) is not None and f.find("m:b", NS).get("val", "1") not in ("0", "false")}
        xfs = st.find("m:cellXfs", NS)
        bold_xf = {i for i, xf in enumerate(xfs if xfs is not None else []) if int(xf.get("fontId", "0")) in bold_fonts}
    rels = {r.get("Id"): r.get("Target") for r in ET.fromstring(z.read("xl/_rels/workbook.xml.rels"))}
    sheets = []
    for s in ET.fromstring(z.read("xl/workbook.xml")).find("m:sheets", NS):
        target = rels[s.get(f"{{{NS['r']}}}id")].lstrip("/")
        target = target if target.startswith("xl/") else "xl/" + target
        cells, bold = {}, set()
        root = ET.fromstring(z.read(target))
        for c in root.iter(f"{{{NS['m']}}}c"):
            t, v = c.get("t"), c.find("m:v", NS)
            if t == "s" and v is not None:
                val = shared[int(v.text)]
            elif t == "inlineStr":
                val = "".join(x.text or "" for x in c.iter(f"{{{NS['m']}}}t"))
            elif v is not None:
                val = v.text
            else:
                continue
            cells[c.get("r")] = val
            if int(c.get("s", "0")) in bold_xf:
                bold.add(c.get("r"))
        sheets.append({"name": s.get("name"), "cells": cells, "bold": sorted(bold, key=lambda r: (len(r), r))})
    return {"sheets": sheets}


# ---------------------------------------------------------------- scenarios

def first_of_prev_month():
    return (TODAY.replace(day=1) - dt.timedelta(days=1)).replace(day=1)


def iso(d):
    return d.isoformat()


def slack_post(name, payload_obj=None, secret=SLACK_SECRET, ts=None, raw_override=None, note=None):
    # Slack sends compact JSON, form-encoded. Ktor's parseUrlEncodedParameters keeps '+' literally,
    # so a space outside a JSON string would break parsing (see case "non-compact-json").
    body = raw_override if raw_override is not None else urllib.parse.urlencode(
        {"payload": json.dumps(payload_obj, separators=(",", ":"))}).encode()
    ts = str(int(time.time())) if ts is None else ts
    sig = "v0=" + hmac.new(secret.encode(), f"v0:{ts}:".encode() + body, hashlib.sha256).hexdigest()
    headers = {"Content-Type": "application/x-www-form-urlencoded",
               "X-Slack-Request-Timestamp": ts, "X-Slack-Signature": sig}
    return case("A-03", name, "POST", "/slack", raw=body, headers=headers, note=note)


def phase_api():
    ids = STATE["ids"]
    print("Phase 1: HTTP interfaces")

    # Platform shell
    case("A-02", "health-check", "GET", "/health-check")
    case("A-01", "root", "GET", "/", note="needs frontend/build; result depends on whether the SPA was built")

    # Auth and provisioning (M-01)
    case("A-04", "no-token", "GET", "/me")
    case("A-04", "bad-token", "GET", "/me", headers={"Authorization": "Bearer not-a-token"})
    try:
        case("A-04", "unverified-email", "GET", "/me", who="unverified")
    except urllib.error.HTTPError as e:
        print(f"  A-04  unverified-email: Keycloak refused the token ({e.code}); recorded as gap")
    _, me_normal = case("A-04", "first-login-normal", "GET", "/me", who="normal")
    _, me_admin = case("A-04", "first-login-admin", "GET", "/me", who="admin")
    case("A-04", "second-login-normal", "GET", "/me", who="normal")
    ids["normal"], ids["admin"] = me_normal["uuid"], me_admin["uuid"]

    # Offices (M-03)
    case("A-23", "create-by-normal-forbidden", "POST", "/offices", who="normal", body={"city": "Nowhere", "country": "XX"})
    case("A-23", "create-rotterdam", "POST", "/offices", who="admin", body={"city": "Rotterdam", "country": "Netherlands"})
    case("A-23", "create-paris", "POST", "/offices", who="admin", body={"city": "Paris", "country": "France"})
    case("A-23", "create-temp", "POST", "/offices", who="admin", body={"city": "Tempville", "country": "Testland"})
    case("A-23", "create-missing-field", "POST", "/offices", who="admin", body={"city": "Nocountry"})
    _, offices = case("A-22", "list", "GET", "/offices", who="normal")
    by_city = {o["city"]: o["uuid"] for o in offices}
    ids.update(rotterdam=by_city["Rotterdam"], paris=by_city["Paris"], tempville=by_city["Tempville"])
    case("A-24", "get", "GET", f"/offices/{ids['paris']}", who="normal")
    case("A-24", "invalid-uuid", "GET", "/offices/not-a-uuid", who="normal")
    case("A-24", "unknown-uuid", "GET", f"/offices/{ZERO_UUID}", who="normal")
    case("A-25", "update", "PUT", f"/offices/{ids['tempville']}", who="admin", body={"city": "Tempville", "country": "Updated"})
    case("A-25", "update-by-normal-forbidden", "PUT", f"/offices/{ids['tempville']}", who="normal", body={"city": "X", "country": "Y"})

    # Dishes (M-04)
    dishes = [
        {"name": "Pasta al pomodoro", "description": "Tomato pasta", "isVegetarian": True},
        {"name": "Chicken curry", "isHalal": True, "isGlutenFree": True},
        {"name": "Salmon salad", "description": "With nuts", "hasSeafood": True, "hasNuts": True, "isLactoseFree": True},
        {"name": "Beef stew", "hasBeef": True, "hasPork": False},
    ]
    for i, d in enumerate(dishes):
        case("A-28", f"create-{i + 1}", "POST", "/dishes", who="admin", body=d)
    case("A-28", "create-by-normal-forbidden", "POST", "/dishes", who="normal", body={"name": "X"})
    _, dl = case("A-27", "list", "GET", "/dishes", who="normal")
    dish = {d["name"]: d["uuid"] for d in dl}
    case("A-29", "get", "GET", f"/dishes/{dish['Chicken curry']}", who="normal")
    case("A-29", "unknown-uuid", "GET", f"/dishes/{ZERO_UUID}", who="normal")
    case("A-30", "update", "PUT", f"/dishes/{dish['Beef stew']}", who="admin",
         body={"name": "Beef stew", "description": "Slow cooked", "hasBeef": True, "isGlutenFree": True})

    # Menus (M-05)
    case("A-33", "create-italian", "POST", "/menus", who="admin",
         body={"name": "Italian", "dishesUuids": [dish["Pasta al pomodoro"], dish["Salmon salad"]]})
    case("A-33", "create-indian", "POST", "/menus", who="admin", body={"name": "Indian", "dishesUuids": [dish["Chicken curry"]]})
    case("A-33", "create-hearty", "POST", "/menus", who="admin", body={"name": "Hearty", "dishesUuids": [dish["Beef stew"]]})
    case("A-33", "create-empty", "POST", "/menus", who="admin", body={"name": "Empty", "dishesUuids": []},
         note="0 dishes: status depends on inserted rows == dishesUuids.size")
    _, ml = case("A-32", "list", "GET", "/menus", who="normal")
    menu = {m["name"]: m["uuid"] for m in ml}
    ids.update(italian=menu["Italian"], indian=menu["Indian"], hearty=menu["Hearty"])
    case("A-34", "get", "GET", f"/menus/{menu['Italian']}", who="normal")
    case("A-05", "list", "GET", "/menusWithDishesInfo", who="normal")
    case("A-06", "get", "GET", f"/menusWithDishesInfo/{menu['Italian']}", who="normal")
    case("A-06", "invalid-uuid", "GET", "/menusWithDishesInfo/not-a-uuid", who="normal")
    case("A-35", "update", "PUT", f"/menus/{menu['Indian']}", who="admin",
         body={"name": "Indian", "dishesUuids": [dish["Chicken curry"], dish["Pasta al pomodoro"]]})

    # Schedules (M-06): upcoming, and in the previous month for the report
    prev = first_of_prev_month()
    plan = [
        ("rotterdam-d1", ids["rotterdam"], ids["italian"], TODAY + dt.timedelta(days=1)),
        ("rotterdam-d3", ids["rotterdam"], ids["indian"], TODAY + dt.timedelta(days=3)),
        ("paris-d2", ids["paris"], ids["indian"], TODAY + dt.timedelta(days=2)),
        ("tempville-d4", ids["tempville"], ids["hearty"], TODAY + dt.timedelta(days=4)),
        ("rotterdam-prev-a", ids["rotterdam"], ids["italian"], prev + dt.timedelta(days=4)),
        # second lunch at the same office on the same day (report groups by office and day, 62686cc)
        ("rotterdam-prev-a2", ids["rotterdam"], ids["hearty"], prev + dt.timedelta(days=4)),
        ("rotterdam-prev-b", ids["rotterdam"], ids["indian"], prev + dt.timedelta(days=6)),
        ("paris-prev", ids["paris"], ids["italian"], prev + dt.timedelta(days=5)),
        ("rotterdam-prev-c", ids["rotterdam"], ids["hearty"], prev + dt.timedelta(days=14)),
    ]
    for name, office, m, d in plan:
        case("A-38", f"create-{name}", "POST", "/schedules", who="admin",
             body={"menuUuid": m, "officeUuid": office, "date": iso(d)})
    case("A-38", "create-by-normal-forbidden", "POST", "/schedules", who="normal",
         body={"menuUuid": ids["italian"], "officeUuid": ids["paris"], "date": iso(TODAY)})
    case("A-38", "create-bad-date", "POST", "/schedules", who="admin",
         body={"menuUuid": ids["italian"], "officeUuid": ids["paris"], "date": "31-12-2026"})
    snapshot("A-38", "after-creates", ["schedules", "attendances", "external_attendances"])
    _, sl = case("A-37", "list", "GET", "/schedules", who="normal")
    sched = {}
    for name, office, m, d in plan:
        sched[name] = next(s["uuid"] for s in sl
                           if s["officeUuid"] == office and s["menuUuid"] == m and dt.date(*s["date"]) == d)
    STATE["sched"] = sched
    case("A-39", "get", "GET", f"/schedules/{sched['paris-d2']}", who="normal")
    case("A-07", "all", "GET", "/schedulesWithMenusInfo", who="normal")
    case("A-07", "from-today", "GET", "/schedulesWithMenusInfo", who="normal", query={"fromdate": iso(TODAY)})
    case("A-07", "from-today-rotterdam", "GET", "/schedulesWithMenusInfo", who="normal",
         query={"fromdate": iso(TODAY), "office": ids["rotterdam"]})
    case("A-07", "bad-fromdate", "GET", "/schedulesWithMenusInfo", who="normal", query={"fromdate": "tomorrow"})
    case("A-08", "get", "GET", f"/schedulesWithMenusInfo/{sched['paris-d2']}", who="normal")
    case("A-40", "move-date", "PUT", f"/schedules/{sched['tempville-d4']}", who="admin",
         body={"menuUuid": ids["hearty"], "officeUuid": ids["tempville"], "date": iso(TODAY + dt.timedelta(days=5))})

    # Recurrent schedules (M-07): CRUD only; generation is phase 2
    case("A-43", "create-paris-weekly", "POST", "/recurrentschedules", who="admin",
         body={"menuUuid": ids["italian"], "officeUuid": ids["paris"], "repetitionDays": 7,
               "nextDate": iso(TODAY + dt.timedelta(days=9))})
    case("A-43", "create-by-normal-forbidden", "POST", "/recurrentschedules", who="normal",
         body={"menuUuid": ids["italian"], "officeUuid": ids["paris"], "repetitionDays": 7, "nextDate": iso(TODAY)})
    _, rl = case("A-42", "list", "GET", "/recurrentschedules", who="normal")
    rec = rl[0]["uuid"]
    case("A-44", "get", "GET", f"/recurrentschedules/{rec}", who="normal")
    case("A-45", "update", "PUT", f"/recurrentschedules/{rec}", who="admin",
         body={"menuUuid": ids["indian"], "officeUuid": ids["paris"], "repetitionDays": 14,
               "nextDate": iso(TODAY + dt.timedelta(days=10))})
    case("A-10", "all", "GET", "/recurrentSchedulesWithMenusInfo", who="normal")
    case("A-10", "paris", "GET", "/recurrentSchedulesWithMenusInfo", who="normal", query={"office": ids["paris"]})
    case("A-11", "get", "GET", f"/recurrentSchedulesWithMenusInfo/{rec}", who="normal")

    # Users (M-02)
    case("A-13", "list-admin", "GET", "/users", who="admin")
    case("A-13", "list-normal-forbidden", "GET", "/users", who="normal")
    case("A-15", "get-own", "GET", f"/users/{ids['normal']}", who="normal")
    case("A-15", "get-other-forbidden", "GET", f"/users/{ids['admin']}", who="normal")
    case("A-16", "set-own-office", "PUT", f"/users/{ids['normal']}", who="normal",
         body={"officeUuid": ids["rotterdam"], "optOutLunches": False})
    case("A-16", "edit-other-forbidden", "PUT", f"/users/{ids['admin']}", who="normal",
         body={"officeUuid": ids["paris"], "optOutLunches": True})
    case("A-16", "admin-sets-office", "PUT", f"/users/{ids['admin']}", who="admin",
         body={"officeUuid": ids["paris"], "optOutLunches": False})
    case("A-14", "create", "POST", "/users", who="admin",
         body={"name": "Golden Extra", "emailAddress": "golden.extra@example.test", "officeUuid": ids["paris"]})
    case("A-14", "create-duplicate-email", "POST", "/users", who="admin",
         body={"name": "Golden Extra Again", "emailAddress": "golden.extra@example.test"})
    case("A-14", "create-by-normal-forbidden", "POST", "/users", who="normal",
         body={"name": "X", "emailAddress": "x@example.test"})

    # Attendance (M-08)
    q = {"fromdate": iso(TODAY)}
    _, att = case("A-12", "normal-from-today", "GET", f"/attendancesWithScheduleInfo/{ids['normal']}", who="normal", query=q)
    case("A-12", "normal-all", "GET", f"/attendancesWithScheduleInfo/{ids['normal']}", who="normal")
    case("A-12", "normal-rotterdam", "GET", f"/attendancesWithScheduleInfo/{ids['normal']}", who="normal",
         query={"fromdate": iso(TODAY), "office": ids["rotterdam"]})
    case("A-12", "other-user-readable", "GET", f"/attendancesWithScheduleInfo/{ids['admin']}", who="normal", query=q,
         note="D-04: no ownership check")
    att_all = json.loads(http("GET", f"/attendancesWithScheduleInfo/{ids['normal']}", "normal")[2])
    att_admin = json.loads(http("GET", f"/attendancesWithScheduleInfo/{ids['admin']}", "admin")[2])
    by_sched = {a["scheduleUuid"]: a["uuid"] for a in att_all}
    by_sched_admin = {a["scheduleUuid"]: a["uuid"] for a in att_admin}
    STATE["att_normal"], STATE["att_admin"] = by_sched, by_sched_admin
    answers = [("rotterdam-d1", True), ("paris-d2", False), ("rotterdam-prev-a", True), ("rotterdam-prev-b", True),
               ("paris-prev", True), ("rotterdam-prev-c", False), ("rotterdam-prev-a2", True)]
    for name, yes in answers:
        case("A-19", f"normal-{name}-{'yes' if yes else 'no'}", "PUT", f"/attendances/{by_sched[sched[name]]}",
             who="normal", body={"isAttending": yes})
    for name in ("rotterdam-d1", "rotterdam-prev-a", "rotterdam-prev-c"):
        case("A-19", f"admin-{name}-yes", "PUT", f"/attendances/{by_sched_admin[sched[name]]}", who="admin",
             body={"isAttending": True})
    case("A-19", "other-user-forbidden", "PUT", f"/attendances/{by_sched_admin[sched['paris-d2']]}", who="normal",
         body={"isAttending": True})
    case("A-19", "admin-for-other", "PUT", f"/attendances/{by_sched[sched['tempville-d4']]}", who="admin",
         body={"isAttending": True})
    case("A-19", "unknown", "PUT", f"/attendances/{ZERO_UUID}", who="normal", body={"isAttending": True})
    case("A-18", "create-own", "POST", "/attendances", who="normal",
         body={"scheduleUuid": sched["rotterdam-d3"], "userUuid": ids["normal"], "isAttending": True},
         note="duplicate of the auto-created row (D-03/IB-03)")
    case("A-18", "create-for-other-forbidden", "POST", "/attendances", who="normal",
         body={"scheduleUuid": sched["rotterdam-d3"], "userUuid": ids["admin"], "isAttending": True})
    case("A-12", "normal-after-answers", "GET", f"/attendancesWithScheduleInfo/{ids['normal']}", who="normal", query=q)

    # Who's joining (M-09)
    _, ext = case("A-21", "from-today", "GET", "/externalAttendancesWithScheduleInfo", who="normal", query=q)
    _, ext_all = case("A-21", "all", "GET", "/externalAttendancesWithScheduleInfo", who="admin")
    ext_by_sched = {e["scheduleUuid"]: e["uuid"] for e in ext_all}
    case("A-20", "admin-sets-guests", "PUT", f"/externalAttendances/{ext_by_sched[sched['rotterdam-d1']]}", who="admin",
         body={"attendancesCount": 3})
    case("A-20", "normal-sets-guests", "PUT", f"/externalAttendances/{ext_by_sched[sched['paris-d2']]}", who="normal",
         body={"attendancesCount": 1}, note="D-04: any user may change guest counts")
    for name, n in (("rotterdam-prev-a", 2), ("rotterdam-prev-b", 5), ("paris-prev", 1), ("rotterdam-prev-a2", 3)):
        case("A-20", f"admin-sets-guests-{name}", "PUT", f"/externalAttendances/{ext_by_sched[sched[name]]}", who="admin",
             body={"attendancesCount": n})
    case("A-20", "negative", "PUT", f"/externalAttendances/{ext_by_sched[sched['rotterdam-d3']]}", who="admin",
         body={"attendancesCount": -1}, note="no range check in API or DB (IB-04)")
    case("A-09", "from-today", "GET", "/schedulesWithAttendanceInfo", who="normal", query=q)
    case("A-09", "from-today-rotterdam", "GET", "/schedulesWithAttendanceInfo", who="normal",
         query={"fromdate": iso(TODAY), "office": ids["rotterdam"]})
    case("A-09", "all", "GET", "/schedulesWithAttendanceInfo", who="normal")
    case("A-21", "after-updates", "GET", "/externalAttendancesWithScheduleInfo", who="normal", query=q)

    # Monthly report on demand (M-10)
    case("A-47", "forbidden-normal", "GET", "/reports", who="normal", query={"year": prev.year, "month": prev.month})
    case("A-47", "missing-params", "GET", "/reports", who="admin")
    case("A-47", "bad-month", "GET", "/reports", who="admin", query={"year": prev.year, "month": 13})
    status, hdr, raw = http("GET", "/reports", "admin", query={"year": prev.year, "month": prev.month})
    report = {"status": status, "headers": kept_headers(hdr)}
    try:
        report["workbook"] = xlsx_to_json(base64.b64decode(raw))
        report["bodyEncoding"] = "base64"
    except Exception as e:  # keep what came back if the contract differs
        report["body"] = raw.decode(errors="replace")
        report["decodeError"] = str(e)
    write_case("A-47", "previous-month", {"method": "GET", "path": "/reports", "as": "admin",
                                           "query": {"year": prev.year, "month": prev.month}}, report)
    print(f"  A-47  previous-month                           {status}")
    status, hdr, raw = http("GET", "/reports", "admin", query={"year": 2023, "month": 1})
    write_case("A-47", "empty-month", {"method": "GET", "path": "/reports", "as": "admin",
                                        "query": {"year": 2023, "month": 1}},
               {"status": status, "headers": kept_headers(hdr), "workbook": xlsx_to_json(base64.b64decode(raw)) if status == 200 else raw.decode()})
    print(f"  A-47  empty-month                              {status}")

    # Slack interaction (M-11), signed with the local secret
    target = STATE["att_normal"][sched["rotterdam-d3"]]
    slack_post("yes", {"callback_id": "Rotterdam_Thursday", "actions": [{"name": "decision", "value": f"{target}_true"}]})
    slack_post("no", {"callback_id": "Rotterdam_Thursday", "actions": [{"name": "decision", "value": f"{target}_false"}]})
    slack_post("yes-bad-callback", {"callback_id": "nounderscore", "actions": [{"name": "decision", "value": f"{target}_true"}]},
               note="D-17: answer stored but error text shown")
    slack_post("malformed-value", {"callback_id": "Rotterdam_Thursday", "actions": [{"name": "decision", "value": "garbage"}]})
    slack_post("unknown-attendance", {"callback_id": "Rotterdam_Thursday", "actions": [{"name": "decision", "value": f"{ZERO_UUID}_true"}]})
    slack_post("no-payload", raw_override=b"foo=bar")
    slack_post("non-compact-json", raw_override=urllib.parse.urlencode({"payload": json.dumps(
        {"callback_id": "Rotterdam_Thursday", "actions": [{"name": "decision", "value": f"{target}_true"}]})}).encode(),
        note="'+' for spaces outside JSON strings is not decoded by the legacy: error text, no update")
    slack_post("bad-signature", {"callback_id": "x_y", "actions": []}, secret="wrong-secret")
    slack_post("stale-timestamp", {"callback_id": "x_y", "actions": []}, ts=str(int(time.time()) - 600))
    case("A-03", "missing-headers", "POST", "/slack", raw=b"payload=%7B%7D",
         headers={"Content-Type": "application/x-www-form-urlencoded"})
    snapshot("A-03", "after-clicks", ["attendances"])

    # Deletes and cascades, last (M-03..M-07, M-02)
    case("A-41", "delete-by-normal-forbidden", "DELETE", f"/schedules/{sched['paris-d2']}", who="normal")
    case("A-41", "delete", "DELETE", f"/schedules/{sched['paris-d2']}", who="admin")
    snapshot("A-41", "after-delete", ["schedules", "attendances", "external_attendances"])
    case("A-46", "delete", "DELETE", f"/recurrentschedules/{rec}", who="admin")
    case("A-31", "delete", "DELETE", f"/dishes/{dish['Salmon salad']}", who="admin")
    snapshot("A-31", "after-delete", ["dishes", "dishes_on_menus"])
    case("A-05", "after-dish-delete", "GET", "/menusWithDishesInfo", who="normal")
    case("A-36", "delete", "DELETE", f"/menus/{ids['hearty']}", who="admin")
    snapshot("A-36", "after-delete", ["menus", "schedules", "attendances", "external_attendances"])
    case("A-26", "delete", "DELETE", f"/offices/{ids['tempville']}", who="admin")
    snapshot("A-26", "after-delete", ["offices", "schedules", "attendances", "external_attendances"])
    extra =next(u["uuid"] for u in json.loads(http("GET", "/users", "admin")[2]) if u["emailAddress"] == "golden.extra@example.test")
    case("A-17", "delete-by-normal-forbidden", "DELETE", f"/users/{extra}", who="normal")
    case("A-17", "delete", "DELETE", f"/users/{extra}", who="admin")
    snapshot("A-17", "after-delete", ["users", "attendances"])
    case("A-13", "after-delete", "GET", "/users", who="admin")
    case("A-12", "normal-final", "GET", f"/attendancesWithScheduleInfo/{ids['normal']}", who="normal",
         note="D-19: cancelled lunches still listed?")
    snapshot("ALL", "end-of-phase-1")
    save_state()


def mailpit_messages():
    with urllib.request.urlopen(f"{MAILPIT}/api/v1/messages") as r:
        return json.load(r).get("messages", [])


def phase_jobs():
    print("Phase 2: scheduled jobs (B-01, B-02)")
    ids = STATE["ids"]
    fire_at = os.environ["GOLDEN_FIRE_AT"]  # epoch seconds when both crons fire, set by run_capture.sh
    # B-01 preconditions: rules at the edges of the window (today < nextDate <= today+7)
    rules = [("next-today", 0, 7), ("next-d1", 1, 7), ("next-d7", 7, 14), ("next-d8", 8, 7), ("next-past", -3, 7),
             ("next-d2-every-3", 2, 3)]
    for name, offset, rep in rules:
        case("B-01", f"precondition-{name}", "POST", "/recurrentschedules", who="admin",
             body={"menuUuid": ids["italian"], "officeUuid": ids["rotterdam"], "repetitionDays": rep,
                   "nextDate": iso(TODAY + dt.timedelta(days=offset))})
    snapshot("B-01", "before", ["recurrent_schedules", "schedules", "attendances", "external_attendances"])
    before_mail = {m["ID"] for m in mailpit_messages()}
    wait = float(fire_at) + 25 - time.time()
    print(f"  waiting {int(max(wait, 0))}s for the jobs to fire")
    time.sleep(max(wait, 0))
    snapshot("B-01", "after", ["recurrent_schedules", "schedules", "attendances", "external_attendances"])

    new = [m for m in mailpit_messages() if m["ID"] not in before_mail]
    out = []
    for m in new:
        with urllib.request.urlopen(f"{MAILPIT}/api/v1/message/{m['ID']}") as r:
            msg = json.load(r)
        entry = {"from": msg.get("From"), "to": msg.get("To"), "subject": msg.get("Subject"),
                 "text": msg.get("Text"), "attachments": []}
        for a in msg.get("Attachments", []):
            with urllib.request.urlopen(f"{MAILPIT}/api/v1/message/{m['ID']}/part/{a['PartID']}") as r:
                data = r.read()
            entry["attachments"].append({"fileName": a.get("FileName"), "contentType": a.get("ContentType"),
                                         "workbook": xlsx_to_json(data)})
        out.append(entry)
    write_case("B-02", "monthly-email", {"trigger": "cron at GOLDEN_FIRE_AT", "reportMonth": "previous month",
                                         "recipients": "EMAIL_RECIPIENTS from run_capture.sh"}, {"messages": out})
    print(f"  B-02  monthly-email                            {len(out)} message(s)")
    # precondition for the S-19 "show inactive" screen case: one inactive user (R-012)
    case("S-19", "precondition-create-inactive-user", "POST", "/users", who="admin",
         body={"name": "Inactive Person", "emailAddress": "inactive.person@example.test", "officeUuid": ids["rotterdam"]})
    psql_exec("update users set is_inactive = true where email_address = 'inactive.person@example.test'")
    save_state()


# ---------------------------------------------------------------- B-03 Slack (test workspace only)

SLACK_API = "https://slack.com/api"
SLACK_TOKEN = os.environ.get("SLACK_TEST_TOKEN", "")
SLACK_TEAM = os.environ.get("SLACK_TEST_TEAM_ID", "")
MAX_TEST_MEMBERS = 10  # a real company workspace has more: refuse it
WEEKDAYS = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"]


def slack(method, **params):
    req = urllib.request.Request(f"{SLACK_API}/{method}", data=urllib.parse.urlencode(params).encode(),
                                 headers={"Authorization": "Bearer " + SLACK_TOKEN})
    for _ in range(3):
        try:
            with urllib.request.urlopen(req, timeout=30) as r:
                res = json.load(r)
            break
        except urllib.error.HTTPError as e:
            if e.code != 429:
                raise
            wait = int(e.headers.get("Retry-After", "60")) + 1
            print(f"  Slack {method} rate limited, waiting {wait}s")
            time.sleep(wait)
    if not res.get("ok"):
        sys.exit(f"Slack {method} failed: {res.get('error')} (scopes needed: {res.get('needed', '')})")
    return res


def slack_guard(full=True):
    """Stop unless the token belongs to the declared test workspace and that workspace is small.
    full=False only checks the team: users.list is heavily rate limited for non-Marketplace apps and the
    legacy job needs it right after (a rate-limited users.list makes the legacy abort the whole run)."""
    if not (SLACK_TOKEN and SLACK_TEAM and SLACK_TEST_EMAIL):
        sys.exit("SLACK_TEST_TOKEN, SLACK_TEST_TEAM_ID and SLACK_TEST_EMAIL must be set (see run_slack.sh)")
    who = slack("auth.test")
    if who.get("team_id") != SLACK_TEAM:
        sys.exit(f"Token belongs to team {who.get('team_id')}, not the declared test team {SLACK_TEAM}: refusing")
    if not full:
        return STATE["slackMemberId"]
    humans = [m for m in slack("users.list")["members"] if not m.get("is_bot") and m["id"] != "USLACKBOT"]
    if len(humans) > MAX_TEST_MEMBERS:
        sys.exit(f"Workspace has {len(humans)} members: not a test workspace, refusing")
    member = [m for m in humans if (m.get("profile", {}).get("email") or "").lower() == SLACK_TEST_EMAIL.lower()]
    if not member:
        sys.exit("SLACK_TEST_EMAIL is not a member of the test workspace (or users:read.email is missing)")
    print(f"  Slack test workspace ok: {who.get('team')} ({len(humans)} human members)")
    STATE["slackMemberId"] = member[0]["id"]
    return member[0]["id"]


def psql_exec(sql):
    subprocess.run(["docker", "compose", "exec", "-T", "postgres", "psql", "-U", "postgres", "-d", DB,
                    "-v", "ON_ERROR_STOP=1", "-q", "-c", sql], check=True, cwd=repo_root())


def sql_str(v):
    return "'" + v.replace("'", "''") + "'"


def phase_slack_setup():
    """App running with the Slack bot disabled. Creates the member and lunches around the D..D+4 window."""
    print("Slack setup (B-03 preconditions)")
    slack_guard()
    ids = STATE["ids"]
    case("B-03", "precondition-create-member", "POST", "/users", who="admin",
         body={"name": "Slack Member", "emailAddress": SLACK_TEST_EMAIL, "officeUuid": ids["rotterdam"]})
    # menu "Indian" so these lunches stand apart from the phase 1 ones; every lunch enrols every user (R-030)
    for offset in (-1, 0, 1, 2, 4, 5):
        case("B-03", f"precondition-lunch-d{offset:+d}", "POST", "/schedules", who="admin",
             body={"menuUuid": ids["indian"], "officeUuid": ids["rotterdam"],
                   "date": iso(TODAY + dt.timedelta(days=offset))})
    member = f"(select uuid from users where email_address = {sql_str(SLACK_TEST_EMAIL)})"
    # D+2 already answered: no reminder expected for it
    psql_exec(f"update attendances set is_attending = true where user_uuid = {member} and schedule_uuid in "
              f"(select uuid from schedules where date = {sql_str(iso(TODAY + dt.timedelta(days=2)))} "
              f"and menu_uuid = {sql_str(ids['indian'])})")
    # run 1 starts with the member marked inactive (R-012: the query skips inactive users, the sync reactivates)
    psql_exec(f"update users set is_inactive = true where uuid = {member}")
    STATE["slackSetupDay"] = iso(TODAY)
    save_state()


def slack_norm(v):
    """Drop Slack's own ids and timestamps; day names inside D..D+4 become D+n (unique in that window)."""
    drop = {"ts", "bot_id", "app_id", "team", "user", "bot_profile", "event_ts", "client_msg_id", "id",
            "blocks", "thread_ts", "fallback", "language"}
    if isinstance(v, dict):
        return {k: slack_norm(x) for k, x in v.items() if k not in drop}
    if isinstance(v, list):
        return [slack_norm(x) for x in v]
    if isinstance(v, str):
        for n in range(5):
            day = (TODAY + dt.timedelta(days=n)).weekday()
            v = re.sub(rf"(?<![A-Za-z]){WEEKDAYS[day]}(?![A-Za-z])", "<weekday " + rel_date(TODAY + dt.timedelta(days=n)) + ">", v)
    return v


def runs_seen(log):
    with open(log) as f:
        text = f.read()
    return len(re.findall(r"Lunchbot (should send a total of \d+ messages|will not send any message)", text))


def phase_slack_runs():
    """App running with SLACKBOT_CRON every 2 minutes (users.list is rate limited). Captures four runs:
    1 member inactive (no DM, reactivated), 2 member active (DMs for D, D+1, D+4), 3 member opted out (no DM),
    4 member inactive again and the only one with open lunches (D-29: early return, no sync, stays inactive)."""
    print("Slack runs (B-03, E-02, I-02)")
    if STATE.get("slackSetupDay") != iso(TODAY):
        sys.exit("slack-setup ran on another day: run run_slack.sh from the start")
    member_id = slack_guard(full=False)
    log = os.environ["GOLDEN_APP_LOG"]
    member = f"(select uuid from users where email_address = {sql_str(SLACK_TEST_EMAIL)})"
    snapshot("B-03", "before", ["users", "attendances"])
    seen = runs_seen(log)
    if seen:
        sys.exit("The reminder job already ran before the 'before' snapshot: run run_slack.sh again")
    labels = ("run1-member-inactive", "run2-member-active", "run3-member-opted-out",
              "run4-member-inactive-alone")
    starts = []
    for run, label in enumerate(labels, 1):
        starts.append(time.time())
        deadline = starts[-1] + 150
        while runs_seen(log) <= seen:
            if time.time() > deadline:
                sys.exit(f"run {run}: the reminder job did not fire within 150s (see {log})")
            time.sleep(1)
        seen += 1
        time.sleep(15)  # let the run finish its Slack calls
        snapshot("B-03", f"after-{label}", ["users", "attendances"])
        if run == 2:
            psql_exec(f"update users set opt_out_lunches = true where uuid = {member}")
        if run == 3:  # D-29: every other user is inactive since run 1, so the member's lunches are the only open ones
            psql_exec(f"update users set opt_out_lunches = false, is_inactive = true where uuid = {member}")
    with open(log) as f:
        aborted = f.read().count("aborting reminder run")
    if aborted:
        sys.exit(f"{aborted} run(s) aborted by the legacy (Slack users.list failed, see {log}): run again later")
    # read the DMs once at the end (conversations.history is limited to about 1 call a minute)
    channel = slack("conversations.open", users=member_id)["channel"]["id"]
    hist = slack("conversations.history", channel=channel, oldest=f"{starts[0] - 5:.6f}", limit=200)["messages"]
    bounds = starts[1:] + [time.time()]
    for run, label in enumerate(labels, 1):
        msgs = sorted((m for m in hist if starts[run - 1] <= float(m["ts"]) < bounds[run - 1]),
                      key=lambda m: float(m["ts"]))
        write_case("B-03", label, {"trigger": "SLACKBOT_CRON every 2 minutes, run %d" % run, "member": "slack-member",
                                   "window": "D..D+4, Europe/Amsterdam"},
                   {"messagesToMember": slack_norm(msgs)})
        print(f"  B-03  {label:40} {len(msgs)} message(s) to the member")
    STATE.pop("slackMemberId", None)  # Slack user id of the tester: not kept
    save_state()


if __name__ == "__main__":
    {"api": phase_api, "jobs": phase_jobs, "slack-setup": phase_slack_setup,
     "slack-runs": phase_slack_runs}[sys.argv[1]]()
