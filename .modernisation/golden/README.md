# Golden datasets

Captured from the **local** legacy at baseline `098abd8`, legacy code unchanged (date and HEAD commit in [`MANIFEST.txt`](MANIFEST.txt); host zone Europe/Paris, JVM locale en_NL, JDK 25; the browser for screens runs in Europe/Amsterdam, same offset). Re-capture with:

```bash
.modernisation/golden/capture/run_capture.sh     # APIs, DB snapshots, jobs, email. ~5 min, needs Docker; local only
.modernisation/golden/capture/run_screens.sh     # screens S-01..S-23. ~2 min, needs port 3000 free
```

Run `run_capture.sh`, `run_screens.sh`, then `run_slack.sh`, **on the same day, in this order**: the screens show the data `run_capture.sh` leaves in the golden database, every date is stored relative to the capture day, and `run_slack.sh` changes the database (the Slack sync marks the fixture users inactive). `run_slack.sh` needs a **test** Slack workspace and its bot token in `~/.config/chef-golden/slack.env` (outside the repo, see the script header); it refuses any other workspace or one with more than 10 members.

What the script does, and why it is safe, is at the top of [`capture/run_capture.sh`](capture/run_capture.sh): isolated database `lunatech-chef-golden`, app on port 8090 started from `installDist` like production, Slack disabled, mail to a throwaway Mailpit, every URL checked to be localhost, Keycloak fixture users only (no personal data), dummy local secrets.

## Layout

`<interface-id>/inputs/<case>.json` is the request (method, path, query, caller `admin` / `normal` / `unverified` / none, body); `<interface-id>/expected/<case>.json` is the normalised response; `expected/<case>.db.json` is a database snapshot after the case. Cases run **in sequence** in one database (see `capture.py`), so a case's preconditions are the cases before it.

Normalisation (signed in `parity.md`): every UUID becomes a stable label `<uuid-n>` (same label = same object across all files), every date becomes `D±n` relative to the capture day; a date that came as a JSON array keeps the marker `["date-array", "D+1"]`.

## Coverage

| Interfaces | Dataset | Cases |
|---|---|---|
| A-01..A-47 (all APIs) | one folder each | 134 HTTP cases incl. 401/403/400/404 paths |
| A-03, E-03, I-03 Slack interaction | `A-03/` | yes, no, malformed, unknown, bad signature, stale timestamp, missing headers, D-17, D-27 |
| I-01 Keycloak | `A-04/` + 401/403 cases everywhere | no token, bad token, unverified email, first and second login |
| B-01 recurrent generation | `B-01/` before/after snapshots | rules at D-3, D, D+1, D+2 (every 3 days), D+7, D+8 |
| B-02, E-01, F-01, I-04 monthly report | `B-02/monthly-email.json` (mail + workbook), `A-47/` (download, empty month) | previous month with 2 offices, 2 weeks, repeated attendee, guest counts; since 2026-12-08 one block per office and day (legacy `62686cc`), with two Rotterdam lunches on the same day (`rotterdam-prev-a2`, D-08) |
| Side effects of deletes | `A-26`, `A-31`, `A-36`, `A-41`, `A-17` `.db.json` | office, dish, menu, schedule, user cascades |
| Whole database at end of phase 1 | `ALL/end-of-phase-1.db.json` | |
| B-03, E-02, I-02 Slack reminders | `B-03/` four runs against the test workspace `chef-golden-test`: DMs read back from Slack (`run*.json`) and `users`/`attendances` snapshots after each run | run 1 member inactive (no DM, sync reactivates, fixture users marked inactive), run 2 member active (DMs for D, D+1, D+4; none for D-1, D+2 answered, D+5), run 3 member opted out (no DM), run 4 member inactive again and the only one with open lunches (no DM, no sync, stays inactive: D-29). Member email masked as `slack-member@example.test`; Slack ids, timestamps and `language` dropped; weekday names inside D..D+4 become `<weekday D+n>` |
| S-01, S-03..S-23 screens | `S-xx/expected/<case>.png` (full page, 1280x800 @1x, Chromium, en-GB, Europe/Amsterdam), `.txt` (visible text), `.calls.json` (API calls made); `inputs/<case>.json` (steps) | 36 cases: anonymous landing and deep link, every admin screen, edit screens reached by clicking Edit, required-field validation on the four "new" forms, normal user screens and admin-route redirects, unverified user, unknown route, `/loginUser`. See `SCREENS-MANIFEST.json` |

**Coverage: 80 of 81 in-scope interfaces** (last capture 2026-12-08, legacy baseline `aa5c15a`).

Screens are compared on functionality only (decision 2026-12-01, `parity.md`): the PNGs are reference, the `.txt` and `.calls.json` files are what the parity tests use. Screens are read-only captures: no Delete click, no valid form submitted. The legacy keeps "Add" buttons disabled while a form is untouched, so validation is shown by typing into and clearing the first field. Before each screenshot the page's visible dates (`26 Nov 2026`, `26-11-2026`) and weekday names are rewritten to `D±n` and `<weekday D±n>`; the monthly report screen's year and month selects are masked.

## Gaps (no dataset)

**Accepted in writing by Tanguy Serrand (tech lead and app owner) on 2026-12-01, at gate 1:** every gap below is accepted for gate 1 and covered in step 3 by targeted tests (stub or fault injection).

| Interface | Why | Proposal |
|---|---|---|
| S-02 OIDC redirect landing | Transient page during login, passes in under a second | Covered indirectly by every login; no screenshot |
| B-03 edge cases not captured: Slack member deactivated (`deleted`), more than one page of members (D-11), rate limit (D-28) | One-member free workspace; D-28 seen once by accident (log only) | Add during step 3 as targeted tests with a stub |
| D-02 (unhandled exception path), D-12 (UTC date shift), D-11 (Slack pagination), D-18 (cache phantom) | Need fault injection, a browser in another timezone, or Slack | Add during step 3 as targeted tests |

## Cases the business should consider adding

You choose; these are suggestions.
- **Month end**: a lunch on the last day of a month and on the 1st, for the report boundaries.
- **Year end / week 53**: a report for December or January (locale week numbering, D-09).
- **DST weekend**: the Monday job right after the last Sunday of March and October.
- **A real-size month**: 30+ attendees, 3 offices, guests every day, to compare with what finance expects (D-08).
- **Known bugs on purpose**: D-01 (deleted user logs in again; needs a fourth Keycloak fixture user), D-06 (recurrent rule of a deleted office keeps generating).
