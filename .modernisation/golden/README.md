# Golden datasets

What the legacy actually does, recorded so that the new system can be compared to it.

## How they were captured

- **Where:** a local, isolated stack (`capture/docker-compose.capture.yml`, project `chef-golden`): Postgres on 55432, Keycloak dev realm on 58081, mailpit SMTP sink on 51025/58025, legacy app on 18080. No production, no real Slack, no real mailbox.
- **Legacy:** baseline `aa5c15a`, built with `installDist`, run with JDK 25 and `-Dconfig.file=capture/capture.conf`. That file replaces `application.conf`, so the developer's `override.conf` is never loaded. JVM `-Duser.timezone=Europe/Amsterdam -Duser.language=en -Duser.country=NL`: confirmed by operations on 2026-12-14 as the production settings (Q-1-05).
- **Jobs:** the recurrent and monthly jobs fire every minute (seconds 30 and 45) so that one run of each is observed. The Slack job stays off.
- **Data:** synthetic. The dev-realm users `admin.user@lunatech.nl` and `normal.user@lunatech.nl`, two invented offices, three dishes, three menus and five lunches.
- **Command:** `.modernisation/golden/capture/run-legacy.sh` from the repo root (about 3 minutes). It recreates the stack, so every run starts from an empty database.

## Normalisation

- UUIDs become labels: `{{office:Rotterdam}}`, `{{schedule:S1}}`, `{{attendance:normal:S1}}`. UUIDs the scenario never named get `{{new-N}}` in order of first appearance.
- Dates become `D±n` relative to the capture day, both in ISO text and in Jackson `[y, m, d]` arrays.
- Nothing else is masked. What may differ is decided in `../parity.md`.
- Week numbers in sheet names (`Week 51`) depend on the capture day. Re-capture, or compare legacy and new on the same day.

## The scenario (lunches)

| Label | Office | Menu | Date | Notes |
|---|---|---|---|---|
| S1 | Rotterdam | Menu A | D+1 | normal yes, admin yes, 3 guests set by the normal user |
| S2 | Rotterdam | Menu B | D+1 | same office and day as S1 (D-1-07); normal no |
| S3 | Amsterdam | Menu A | D+2, moved to D+3 | admin answers yes for the normal user |
| S4 | Rotterdam | Menu A | 10th of last month | both yes, 2 guests: drives the monthly email |
| S5 | Rotterdam | Menu B | D+9 | answered through Slack |
| R1/R2/R3/R4 | recurrent | | D+4 / D+0 / D+20 / D+5 | B-01. R4 uses Menu C, deleted before the job runs (D-1-19) |

## Coverage

Captured: A-01 to A-18, B-01, E-01 (with B-02, F-01, E-03 and E-04), CORS (steps 122-129, added 2026-12-14) and DECODE (steps 130-201, captured 2026-12-15, see `DECODE/README.md`). 201 steps. Two complete captures on 2026-12-14, each on a fresh database, gave identical files (checked on the 109-step version of the scenario; the 121-step version was captured once).

- Authorisation: anonymous (401) is captured on `/me`, `/offices`, `/schedulesWithMenusInfo`, `/users`, `/reports` and `PUT /attendances`. It is **not** captured on every endpoint (gap). The unverified-email user is captured on `/me` only.
- `A-04/expected/015` contains a serialised Java stack trace that includes the JDK version (D-1-11). It changes with the JDK; the signed mask in `parity.md` covers it (status code and presence of a body only). Gaps: see the README in `S-screens/`, `A-19/`, `B-03/`, `B-04/`. All four were accepted in writing by the decider on 2026-12-14. No extra golden cases were asked for at this stage (Q-1-10).

## Cases the business should consider adding

The business picks; these are suggestions. A month with two lunches on the same day in one office (D-1-07). A December/January month (week numbering, D-1-08). A user with an accented or very long name. An office deleted on the day of its lunch (R-1-13). A recurring lunch after a missed Monday run (D-1-09). A user who left Slack (R-1-26, gap).
