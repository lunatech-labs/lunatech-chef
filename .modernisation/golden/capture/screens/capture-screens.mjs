// Screen capture of the legacy Lunatech Chef SPA (S-01..S-23) for the visual parity decided on 2026-11-26.
//
// For every screen and role it writes, under .modernisation/golden/<S-id>/:
//   inputs/<case>.json          how the screen was reached (role, steps)
//   expected/<case>.png         full-page screenshot, dates rewritten to D±n before the shot
//   expected/<case>.txt         visible text after the same normalisation
//   expected/<case>.calls.json  API calls the screen made (method, normalised path and query, status)
//
// Read-only on purpose: it only navigates, clicks "Edit" (navigation) and submits EMPTY forms to show
// validation. It never clicks Delete and never submits a valid form.
//
// Run through run_screens.sh, which starts the legacy, builds and serves the SPA, and checks every URL is local.

import { chromium } from "playwright";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const GOLDEN = path.resolve(HERE, "..", "..");
const SPA = process.env.GOLDEN_SPA_URL ?? "http://localhost:3000";
const API = process.env.GOLDEN_APP_URL ?? "http://localhost:8090";
const PASSWORD = process.env.GOLDEN_FIXTURE_PASSWORD ?? "lunachef"; // local Keycloak fixture, not a real account
const USERS = {
  admin: "admin.user@lunatech.nl",
  normal: "normal.user@lunatech.nl",
  unverified: "unverified.user@lunatech.nl",
};

for (const u of [SPA, API]) {
  const host = new URL(u).hostname;
  if (host !== "localhost" && host !== "127.0.0.1") throw new Error(`Refusing non-local URL ${u}`);
}

// ------------------------------------------------------------ normalisation (same rules as capture.py)

const today = new Date();
const TODAY = [today.getFullYear(), today.getMonth() + 1, today.getDate()];

const statePath = path.join(HERE, "..", "out", "state.json");
const uuidLabels = fs.existsSync(statePath) ? JSON.parse(fs.readFileSync(statePath, "utf8")).uuids : {};
const UUID_RE = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/gi;
const label = (u) => {
  u = u.toLowerCase();
  if (u === "00000000-0000-0000-0000-000000000000") return "<uuid-zero>";
  if (!(u in uuidLabels)) uuidLabels[u] = `<uuid-${Object.keys(uuidLabels).length + 1}>`;
  return uuidLabels[u];
};
const relDate = (y, m, d) => {
  const n = Math.round((Date.UTC(y, m - 1, d) - Date.UTC(...[TODAY[0], TODAY[1] - 1, TODAY[2]])) / 86400000);
  return n === 0 ? "D" : n > 0 ? `D+${n}` : `D${n}`;
};
const normText = (s) =>
  s.replace(UUID_RE, label).replace(/\b(\d{4})-(\d{2})-(\d{2})\b/g, (_, y, m, d) => relDate(+y, +m, +d));

// Runs inside the page: rewrites visible dates and weekday names so screenshots do not depend on the day.
function normalisePage(todayParts) {
  const months = { Jan: 1, Feb: 2, Mar: 3, Apr: 4, May: 5, Jun: 6, Jul: 7, Aug: 8, Sep: 9, Oct: 10, Nov: 11, Dec: 12 };
  const t0 = Date.UTC(todayParts[0], todayParts[1] - 1, todayParts[2]);
  const rel = (y, m, d) => {
    const n = Math.round((Date.UTC(y, m - 1, d) - t0) / 86400000);
    return n === 0 ? "D" : n > 0 ? `D+${n}` : `D${n}`;
  };
  const norm = (s) =>
    s
      .replace(/\b(\d{1,2})\s+(Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\s+(\d{4})\b/g, (_, d, mo, y) => rel(+y, months[mo], +d))
      .replace(/\b(\d{2})-(\d{2})-(\d{4})\b/g, (_, d, m, y) => rel(+y, +m, +d))
      .replace(/\b(\d{4})-(\d{2})-(\d{2})\b/g, (_, y, m, d) => rel(+y, +m, +d))
      // parity.md 2026-12-01: a weekday becomes the offset of that weekday within D-3..D+3 (unique there),
      // so a wrong-day error stays visible
      .replace(/\b(Monday|Tuesday|Wednesday|Thursday|Friday|Saturday|Sunday)\b/g, (w) => {
        const names = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
        let n = (names.indexOf(w) - new Date(t0).getUTCDay() + 7) % 7;
        if (n > 3) n -= 7;
        return `<weekday ${n === 0 ? "D" : n > 0 ? `D+${n}` : `D${n}`}>`;
      });
  for (const el of document.body.querySelectorAll("*")) {
    const kids = [...el.childNodes];
    if (kids.length && kids.every((n) => n.nodeType === Node.TEXT_NODE)) {
      const v = norm(el.textContent);
      if (v !== el.textContent) el.textContent = v;
    }
    if (el instanceof HTMLInputElement && el.value) {
      const v = norm(el.value);
      if (v !== el.value) el.value = v;
    }
  }
}

// ------------------------------------------------------------ helpers

const written = [];

function writeJson(file, obj) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, JSON.stringify(obj, null, 2) + "\n");
}

async function settle(page) {
  await page.waitForLoadState("networkidle").catch(() => {});
  await page.waitForTimeout(400);
}

async function shoot(page, calls, screen, name, steps, opts = {}) {
  await settle(page);
  await page.evaluate(normalisePage, TODAY);
  const base = path.join(GOLDEN, screen);
  fs.mkdirSync(path.join(base, "expected"), { recursive: true });
  const mask = (opts.mask ?? []).map((sel) => page.locator(sel));
  await page.screenshot({ path: path.join(base, "expected", `${name}.png`), fullPage: true, animations: "disabled", caret: "hide", mask });
  const text = normText(await page.locator("body").innerText());
  fs.writeFileSync(path.join(base, "expected", `${name}.txt`), text + "\n");
  writeJson(path.join(base, "expected", `${name}.calls.json`), calls.splice(0));
  writeJson(path.join(base, "inputs", `${name}.json`), { url: normText(new URL(page.url()).pathname), steps, masks: opts.mask ?? [] });
  written.push(`${screen}/${name}`);
  console.log(`  ${screen.padEnd(5)} ${name}`);
}

function recordCalls(page) {
  const calls = [];
  page.on("response", (res) => {
    const u = new URL(res.url());
    if (u.origin !== new URL(API).origin) return;
    if (res.request().method() === "OPTIONS") return;
    calls.push({ method: res.request().method(), path: normText(u.pathname), query: normText(u.search), status: res.status() });
  });
  return calls;
}

async function login(page, who) {
  await page.goto(SPA + "/");
  await page.getByRole("button", { name: "Sign in" }).click();
  await page.locator("#username").fill(USERS[who]);
  await page.locator("#password").fill(PASSWORD);
  await page.locator("#kc-login").click();
  await page.waitForURL((u) => u.origin === new URL(SPA).origin, { timeout: 30000 });
}

async function newSession(browser) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: 1, locale: "en-GB", timezoneId: "Europe/Amsterdam" });
  const page = await context.newPage();
  return { context, page, calls: recordCalls(page) };
}

async function clickEditIn(page, tableIndex) {
  const tables = page.locator("table");
  if ((await tables.count()) <= tableIndex) return false;
  const btn = tables.nth(tableIndex).getByRole("button", { name: "Edit" }).first();
  if (!(await btn.count())) return false;
  await btn.click();
  return true;
}

// The legacy disables the submit button while the form is pristine (react-final-form), so an empty
// form cannot be submitted. To show the validation messages without saving anything, type into the
// first text field, clear it and leave it. Returns the step description for the inputs file.
async function touchRequired(page, buttonName) {
  const button = page.getByRole("button", { name: buttonName });
  const disabled = await button.isDisabled();
  const field = page.locator("input[type=text], input:not([type])").first();
  await field.fill("x");
  await field.fill("");
  await field.press("Tab");
  return `submit button "${buttonName}" ${disabled ? "disabled while pristine" : "enabled while pristine"}; typed and cleared first text field, then Tab`;
}

const failures = [];
async function step(name, fn) {
  try {
    await fn();
  } catch (e) {
    failures.push({ step: name, error: e.message.split("\n")[0] });
    console.log(`  FAILED ${name}: ${e.message.split("\n")[0]}`);
  }
}

// ------------------------------------------------------------ scenarios

async function anonymous(browser) {
  const { context, page, calls } = await newSession(browser);
  await page.goto(SPA + "/");
  await shoot(page, calls, "S-01", "anonymous-landing", ["open /"]);
  await page.goto(SPA + "/alloffices");
  await shoot(page, calls, "S-01", "anonymous-deep-link", ["open /alloffices without session"]);
  await context.close();
}

async function admin(browser) {
  const { context, page, calls } = await newSession(browser);
  await login(page, "admin");
  await shoot(page, calls, "S-04", "admin-my-lunches", ["login as admin", "land on /"]);
  await shoot(page, calls, "S-22", "admin-shell", ["login as admin"]);

  const visit = async (route, screen, name, opts) => {
    await page.goto(SPA + route);
    await shoot(page, calls, screen, name, [`open ${route}`], opts);
  };
  await visit("/whoisjoining", "S-05", "admin-whos-joining");
  await visit("/userProfile", "S-06", "admin-profile");
  await visit("/alloffices", "S-07", "admin-offices");
  await step("edit 0", async () => {
    if (await clickEditIn(page, 0)) await shoot(page, calls, "S-09", "admin-edit-office", ["open /alloffices", "click first Edit"]);
  });
  await visit("/newoffice", "S-08", "admin-new-office");
  await step("S-08 validation", async () => {
    const how = await touchRequired(page, "Add Office");
    await shoot(page, calls, "S-08", "admin-new-office-required-field-touched", ["open /newoffice", how]);
  });

  await visit("/alldishes", "S-10", "admin-dishes");
  await step("edit 0", async () => {
    if (await clickEditIn(page, 0)) await shoot(page, calls, "S-12", "admin-edit-dish", ["open /alldishes", "click first Edit"]);
  });
  await visit("/newdish", "S-11", "admin-new-dish");
  await step("S-11 validation", async () => {
    const how = await touchRequired(page, "Add Dish");
    await shoot(page, calls, "S-11", "admin-new-dish-required-field-touched", ["open /newdish", how]);
  });

  await visit("/allmenus", "S-13", "admin-menus");
  await step("edit 0", async () => {
    if (await clickEditIn(page, 0)) await shoot(page, calls, "S-15", "admin-edit-menu", ["open /allmenus", "click first Edit"]);
  });
  await visit("/newmenu", "S-14", "admin-new-menu");
  await step("S-14 validation", async () => {
    const how = await touchRequired(page, "Add Menu");
    await shoot(page, calls, "S-14", "admin-new-menu-required-field-touched", ["open /newmenu", how]);
  });

  await visit("/allschedules", "S-16", "admin-schedules");
  await step("edit 0", async () => {
    if (await clickEditIn(page, 0)) await shoot(page, calls, "S-18", "admin-edit-single-schedule", ["open /allschedules", "click first Edit in single schedules"]);
  });
  await page.goto(SPA + "/allschedules");
  await settle(page);
  await step("edit 1", async () => {
    if (await clickEditIn(page, 1)) await shoot(page, calls, "S-18", "admin-edit-recurrent-schedule", ["open /allschedules", "click first Edit in recurrent schedules"]);
  });
  await visit("/newschedule", "S-17", "admin-new-schedule");
  await step("S-17 validation", async () => {
    const how = await touchRequired(page, "Add Schedule");
    await shoot(page, calls, "S-17", "admin-new-schedule-required-field-touched", ["open /newschedule", how]);
  });

  await visit("/allusers", "S-19", "admin-employees");
  const showInactive = page.getByLabel(/inactive/i);
  if (await showInactive.count()) {
    await showInactive.first().check();
    await shoot(page, calls, "S-19", "admin-employees-show-inactive", ["open /allusers", "tick Show inactive"]);
  }
  await page.goto(SPA + "/allusers");
  await settle(page);
  await step("edit 0", async () => {
    if (await clickEditIn(page, 0)) await shoot(page, calls, "S-20", "admin-edit-employee", ["open /allusers", "click first Edit"]);
  });

  // The report screen preselects the current year and month: masked so the shot does not change monthly.
  await visit("/monthlyreports", "S-21", "admin-monthly-reports", { mask: ["select"] });
  await visit("/loginUser", "S-23", "admin-login-user-route");
  await visit("/no-such-page", "S-22", "admin-unknown-route");
  await context.close();
}

async function normal(browser) {
  const { context, page, calls } = await newSession(browser);
  await login(page, "normal");
  await shoot(page, calls, "S-04", "normal-my-lunches", ["login as normal user", "land on /"]);
  await shoot(page, calls, "S-22", "normal-shell", ["login as normal user"]);
  for (const [route, screen, name] of [
    ["/whoisjoining", "S-05", "normal-whos-joining"],
    ["/userProfile", "S-06", "normal-profile"],
    ["/alloffices", "S-07", "normal-admin-route-redirect"],
    ["/monthlyreports", "S-21", "normal-admin-route-redirect"],
  ]) {
    await page.goto(SPA + route);
    await shoot(page, calls, screen, name, [`open ${route} as normal user`]);
  }
  await context.close();
}

async function unverified(browser) {
  const { context, page, calls } = await newSession(browser);
  try {
    await login(page, "unverified");
    await page.waitForTimeout(3000);
    await shoot(page, calls, "S-03", "unverified-after-login", ["login as user with email_verified=false", "wait 3s"]);
  } catch (e) {
    await shoot(page, calls, "S-03", "unverified-after-login", ["login as user with email_verified=false", `stopped: ${e.message.split("\n")[0]}`]);
  }
  await context.close();
}

const browser = await chromium.launch();
const browserVersion = browser.version();
try {
  for (const [label, fn] of [["anonymous", anonymous], ["admin", admin], ["normal user", normal], ["unverified user", unverified]]) {
    console.log(`Screens: ${label}`);
    await step(`scenario ${label}`, () => fn(browser));
  }
} finally {
  await browser.close();
}
writeJson(path.join(GOLDEN, "SCREENS-MANIFEST.json"), {
  capturedOn: TODAY.join("-"),
  viewport: "1280x800@1x",
  browser: `chromium ${browserVersion}`,
  locale: "en-GB",
  timezone: "Europe/Amsterdam",
  cases: written,
  failures,
});
console.log(`${written.length} screen cases written, ${failures.length} failure(s)`);
if (failures.length) process.exitCode = 1;
